import { Button as OldButton } from "@fixture/ui/controls";
import * as OldUI from "@fixture/ui/controls";
import { NewButton } from "./packages/v2/barrel";
import * as NewUI from "./packages/v2/barrel";

export function Wrapper() {
  return <OldButton size="large" />;
}

export function Mixed(props) {
  return (
    <>
      <OldButton size="small" />
      <OldButton {...props} />
      <Wrapper />
      <NewButton />
      <NewUI.NewButton />
      <OldUI.Button />
    </>
  );
}
