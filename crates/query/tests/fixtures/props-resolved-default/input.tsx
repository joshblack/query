import { forwardRef } from 'react'
import type { ForwardRefComponent } from './polymorphic'

type Props = {
  variant?: 'primary' | 'danger'
}

export default forwardRef(({ variant }, ref) => (
  <button data-variant={variant} />
)) as ForwardRefComponent<'button', Props>
