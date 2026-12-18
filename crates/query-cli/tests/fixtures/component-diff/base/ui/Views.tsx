import { Child } from "./child";
import type { LabelProps } from "./types";

export function Card({ label = "New" }: { label?: string }) {
  return <article>{label}</article>;
}

export const Screen = () => <Child />;
export const Label = ({ label }: LabelProps) => <span>{label}</span>;
export const Retired = () => <aside />;
export const Stable = () => <footer />;
export const Logic = () => {
  const active = true;
  return <div>{active}</div>;
};
const prefix = "x"; export const Unicode = () => <i>{prefix}</i>;
