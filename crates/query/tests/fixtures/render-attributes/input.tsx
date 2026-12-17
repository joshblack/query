export function T1({ label, ...rest }: { label: string }) {
  return <><label htmlFor="name">{label}<input disabled id="name" value={label} {...rest} /></label></>
}
