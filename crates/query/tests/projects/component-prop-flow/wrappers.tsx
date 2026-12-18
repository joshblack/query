import { Button } from "./button";

type Props = Record<string, string>;

export function Rename({ tone: appearance }: Props) {
  return <Button variant={appearance} />;
}

export function Forward(props: Props) {
  return <Rename {...props} />;
}

export function ReadMember(props: Props) {
  return <Button variant={props["tone"]} />;
}

export function Rest({ label: _label, ...rest }: Props) {
  return <Button {...rest} />;
}

export function Strip({ variant: _variant, ...rest }: Props) {
  return <Button {...rest} />;
}

export function Fixed(props: Props) {
  return <Button {...props} variant="danger" />;
}

export function Override(props: Props) {
  return <Button variant="plain" {...props} />;
}

export function Opaque({ config }: { config: Props }) {
  return <Button variant="plain" {...config} />;
}

export function Either(props: Props) {
  return (
    <>
      <Button variant={props.primary} />
      <Button variant={props.secondary} />
    </>
  );
}

export function Cycle(props: Props) {
  return (
    <>
      <Rename tone={props.intent} />
      <Loop tone={props.intent} />
    </>
  );
}

export function Loop(props: Props) {
  return <Cycle intent={props.tone} />;
}
