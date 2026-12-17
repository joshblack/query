import { A, Spread, WithoutSize } from "./direct";

export function B() {
  return <A />;
}

export function C() {
  return <B />;
}

export function Possible() {
  return <Spread />;
}

export function Unrelated() {
  return <WithoutSize />;
}
