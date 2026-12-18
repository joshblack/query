import { Child } from "./child";
import type { LabelProps } from "./types";

export function Card({ label = "Updated" }: { label?: string }) {
  return <section>{label}</section>;
}

export const Screen = () => <Child />;
export const Label = ({ label }: LabelProps) => <span>{label}</span>;
export const Added = () => <main />;
export const Stable = () => <footer />;
export const Logic = () => {
  const active = false;
  return <div>{active}</div>;
};
const prefix = "😀"; export const Unicode = () => <i>{prefix}</i>;
