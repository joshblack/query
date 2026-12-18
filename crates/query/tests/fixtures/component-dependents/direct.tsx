import { Menu } from "./barrel";
import * as Primer from "@primer/react";
import { ActionMenu as OtherMenu } from "@other/ui";
import { Screen } from "./indirect";

export function Toolbar() {
  return (
    <>
      <Menu />
      <Primer.ActionMenu />
      <Screen />
    </>
  );
}

export function Sidebar() {
  return <Primer.ActionMenu />;
}

export function Other() {
  return <OtherMenu />;
}

export function ReferenceOnly() {
  return <div data-menu={Menu} />;
}
