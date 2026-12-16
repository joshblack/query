export const T = ({
  label,
  disabled = false,
  ...rest
}) => <button {...rest} disabled={disabled}>{label}</button>
