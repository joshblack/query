import { BrowsePage } from "../../../../browse-page";
import type { Search } from "../../../../node-details";
import type { ProjectParams } from "../../../../project-config";

export default function Components({
  params,
  searchParams,
}: {
  params: Promise<ProjectParams>;
  searchParams: Promise<Search>;
}) {
  return (
    <BrowsePage title="Components" query="components" params={params} searchParams={searchParams} />
  );
}
