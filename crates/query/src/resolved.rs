use std::{path::Path, sync::Arc};

use serde::Serialize;
use tsrs_ast::{Node, SymbolFlags};
use tsrs_checker::TypeFormatFlags;
use tsrs_compiler::{
    Program, ProgramOptions, free_unshared_program, new_compiler_host, new_program,
};
use tsrs_core::{P, context::Context};
use tsrs_tsoptions::ParseConfigHost;
use tsrs_vfs::{FS, bundled, osvfs};

use crate::{ModuleId, Project, insights::package_name};

/// Props computed by the TypeScript checker for the component's props type.
#[derive(Debug, Serialize)]
pub struct ResolvedProps {
    /// The project-relative `tsconfig.json` used to build the program.
    pub tsconfig: String,
    pub props: Vec<ResolvedProp>,
}

#[derive(Debug, Serialize)]
pub struct ResolvedProp {
    pub name: String,
    #[serde(rename = "type")]
    pub type_text: String,
    pub optional: bool,
    /// Where the prop is declared, or `null` for TypeScript's bundled libraries.
    pub origin: Option<PropOrigin>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum PropOrigin {
    Module { module: ModuleId, path: String },
    Package { package: String },
}

struct ConfigHost {
    fs: Arc<dyn FS>,
    directory: String,
}

impl ParseConfigHost for ConfigHost {
    fn fs(&self) -> &dyn FS {
        &*self.fs
    }

    fn get_current_directory(&self) -> &str {
        &self.directory
    }
}

/// Frees a one-shot program once every checker handle is gone.
struct OwnedProgram(&'static Program);

impl Drop for OwnedProgram {
    fn drop(&mut self) {
        // SAFETY: the program came from `new_program`, never shared data with another program, and every
        // checker handle and node reference borrowed from it is dropped before this guard.
        unsafe { free_unshared_program(self.0) };
    }
}

/// Resolves the props type at `start..end` (byte offsets) in the project module at `path` with the
/// nearest `tsconfig.json`. Returns `None` without a tsconfig, or when the module is not part of its
/// program.
pub(crate) fn resolve_props(
    project: &Project,
    path: &str,
    start: u32,
    end: u32,
) -> Option<ResolvedProps> {
    let tsconfig = nearest_tsconfig(&project.root, path)?;
    let root = project.root.to_str()?;
    let config_path = format!("{root}/{tsconfig}");
    let directory = config_path.rsplit_once('/')?.0.to_owned();
    let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(osvfs::fs()));
    let host = ConfigHost {
        fs: Arc::clone(&fs),
        directory: directory.clone(),
    };
    let (config, errors) = tsrs_tsoptions::get_parsed_command_line_of_config_file(
        &config_path,
        None,
        None,
        &host,
        None,
    );
    if !errors.is_empty() {
        return None;
    }
    let compiler_host = new_compiler_host(
        &directory,
        fs,
        &bundled::default_lib_path(),
        None,
        None,
        None,
    );
    let ctx = Context::background();
    let program =
        OwnedProgram(new_program(&ctx, ProgramOptions::new(P::new(config?), compiler_host)).ok()?);
    let props = {
        let source = program.0.get_source_file(&format!("{root}/{path}"))?;
        let node = find_node(source.as_node(), source.text(), start, end)?;
        let mut checker = program.0.get_type_checker_for_file(&ctx, source);
        let ty = checker.get_type_at_location(node);
        let flags = TypeFormatFlags::AllowUniqueESSymbolType
            | TypeFormatFlags::UseAliasDefinedOutsideCurrentScope;
        checker
            .get_properties_of_type_exported(ty)
            .iter()
            .map(|&symbol| {
                let prop_type = checker.get_type_of_symbol_exported(symbol);
                ResolvedProp {
                    name: symbol.name().to_owned(),
                    type_text: checker.type_to_string_ex_exported(prop_type, None, flags, None),
                    optional: symbol.flags().contains(SymbolFlags::Optional),
                    origin: symbol
                        .declarations()
                        .first()
                        .and_then(|&node| tsrs_ast::get_source_file_of_node(node))
                        .and_then(|file| origin(project, root, file.file_name())),
                }
            })
            .collect()
    };
    Some(ResolvedProps { tsconfig, props })
}

fn nearest_tsconfig(root: &Path, path: &str) -> Option<String> {
    let mut directory = path.rsplit_once('/').map_or("", |(directory, _)| directory);
    loop {
        let candidate = if directory.is_empty() {
            "tsconfig.json".to_owned()
        } else {
            format!("{directory}/tsconfig.json")
        };
        if root.join(&candidate).is_file() {
            return Some(candidate);
        }
        if directory.is_empty() {
            return None;
        }
        directory = directory.rsplit_once('/').map_or("", |(parent, _)| parent);
    }
}

/// Finds the deepest node spanning exactly `start..end`, ignoring leading trivia.
fn find_node(node: P<Node>, text: &str, start: u32, end: u32) -> Option<P<Node>> {
    let mut found = None;
    node.for_each_child(&mut |child| {
        let (Some(pos), Some(child_end)) =
            (child.pos().source_offset(), child.end().source_offset())
        else {
            return false;
        };
        let child_start = tsrs_scanner::skip_trivia(text, pos);
        if child_start <= start && end <= child_end {
            found = find_node(child, text, start, end)
                .or_else(|| (child_start == start && child_end == end).then_some(child));
            return true;
        }
        false
    });
    found
}

fn origin(project: &Project, root: &str, file: &str) -> Option<PropOrigin> {
    if let Some((_, rest)) = file.rsplit_once("/node_modules/") {
        let package = package_name(rest);
        let package = package
            .strip_prefix("@types/")
            .map_or_else(|| package.to_owned(), types_package_name);
        return Some(PropOrigin::Package { package });
    }
    let path = file.strip_prefix(root)?.strip_prefix('/')?;
    Some(PropOrigin::Module {
        module: project.module_id(path),
        path: path.to_owned(),
    })
}

/// Maps a DefinitelyTyped package name back to the package it types (`babel__core` -> `@babel/core`).
fn types_package_name(name: &str) -> String {
    match name.split_once("__") {
        Some((scope, name)) => format!("@{scope}/{name}"),
        None => name.to_owned(),
    }
}
