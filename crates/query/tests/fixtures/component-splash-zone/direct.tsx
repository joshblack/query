import { Primitive as Renamed } from "./barrel";
import * as UI from "@fixture/ui";

export function A() {
  return (
    <>
      <Renamed size="small" />
      <Renamed size="large" />
    </>
  );
}

export function Spread(props: Record<string, unknown>) {
  return (
    <>
      <UI.Button {...props} />
      <A />
    </>
  );
}

export function WithoutSize() {
  return <Renamed variant="plain" />;
}

export function Shadowed({ Renamed }: { Renamed: () => JSX.Element }) {
  return <Renamed size="small" />;
}
