import { forwardRef } from 'react'
import type { PolymorphicForwardRefComponent } from './polymorphic'

type Props = {
  disabled?: boolean
}

export const T = forwardRef<HTMLButtonElement, Props>(({ disabled }, ref) => (
  <button ref={ref} disabled={disabled} />
)) as PolymorphicForwardRefComponent<'button', Props>
