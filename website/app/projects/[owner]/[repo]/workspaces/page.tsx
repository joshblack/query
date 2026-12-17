import { BrowsePage } from "../../../../browse-page";
import type { Search } from "../../../../node-details";
import type { ProjectParams } from "../../../../project-config";

export default function Workspaces({
  params,
  searchParams,
}: {
  params: Promise<ProjectParams>;
  searchParams: Promise<Search>;
}) {
  return (
    <BrowsePage title="Workspaces" query="workspaces" params={params} searchParams={searchParams} />
  );
}
