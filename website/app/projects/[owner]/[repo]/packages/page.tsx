import { BrowsePage } from "../../../../browse-page";
import type { Search } from "../../../../node-details";
import type { ProjectParams } from "../../../../project-config";

export default function Packages({
  params,
  searchParams,
}: {
  params: Promise<ProjectParams>;
  searchParams: Promise<Search>;
}) {
  return (
    <BrowsePage title="Packages" query="packages" params={params} searchParams={searchParams} />
  );
}
