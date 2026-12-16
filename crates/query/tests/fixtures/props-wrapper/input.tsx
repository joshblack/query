import { forwardRef, memo } from 'react'

type Props = {
  label?: string
  disabled: boolean
}

export const T = memo(forwardRef<HTMLButtonElement, Props>(
  ({ label: text = 'Save', ...rest }, ref) => <button {...rest} ref={ref}>{text}</button>
))
