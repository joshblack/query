export function T(props: {
  label: string
  disabled?: boolean
}) {
  return <button disabled={props.disabled}>{props.label}</button>
}
