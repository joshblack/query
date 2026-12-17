import { forwardRef } from 'react'
import type { ForwardRefComponent } from './polymorphic'

type Props = {
  variant?: 'primary' | 'danger'
}

export const T = forwardRef(({ variant }, ref) => (
  <button data-variant={variant} />
)) as ForwardRefComponent<'button', Props>
