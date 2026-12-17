import "server-only";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { cache } from "react";

const exec = promisify(execFile);

async function git(root: string, ...args: Array<string>) {
  const { stdout } = await exec("git", ["-C", root, "--literal-pathspecs", ...args]);
  return stdout;
}

/** Returns the GitHub repository and commit for a checkout, if `origin` is on GitHub. */
export const projectCheckout = cache(async function projectCheckout(root: string) {
  try {
    const [remote, revision, prefix] = await Promise.all([
      git(root, "config", "--get", "remote.origin.url"),
      git(root, "rev-parse", "--verify", "HEAD"),
      git(root, "rev-parse", "--show-prefix"),
    ]);
    const repo =
      /^(?:https:\/\/github\.com\/|ssh:\/\/git@github\.com\/|git@github\.com:)([\w.-]+\/[\w.-]+)$/i
        .exec(remote.trim())?.[1]
        ?.replace(/\.git$/, "");
    const sha = revision.trim();
    if (repo && /^[0-9a-f]{40,64}$/.test(sha)) {
      return { root, repo, sha, prefix: prefix.trimEnd() };
    }
  } catch {
    return;
  }
});

export async function sourceFiles(root: string, paths: ReadonlyArray<string>) {
  const urls = new Map<string, string>();
  if (!paths.length) {
    return urls;
  }
  const project = await projectCheckout(root);
  if (!project) {
    return urls;
  }
  try {
    const entries = await git(
      project.root,
      "ls-tree",
      "--full-tree",
      "-z",
      "--name-only",
      project.sha,
      "--",
      ...paths.map((path) => {
        return project.prefix + path;
      }),
    );
    const committed = new Set(entries.split("\0"));
    for (const path of paths) {
      const file = project.prefix + path;
      if (committed.has(file)) {
        urls.set(
          path,
          `https://github.com/${project.repo}/blob/${project.sha}/${file.split("/").map(encodeURIComponent).join("/")}`,
        );
      }
    }
  } catch {
    return urls;
  }
  return urls;
}
