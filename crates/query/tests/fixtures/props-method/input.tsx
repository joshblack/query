interface Props {
  /** Called on click. */
  onClick(): void
  onChange?<T>(this: Window, value: T): boolean
  onFocus()
  label: string
}

export const T = ({ label }: Props) => <button>{label}</button>
