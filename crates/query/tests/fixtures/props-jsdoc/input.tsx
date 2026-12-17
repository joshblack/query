import type { SharedProps } from './shared'

type Props = SharedProps & {
  /** The visual style of the button. */
  variant?: 'primary' | 'danger'
  /**
   * The size of the button.
   *
   * Use `small` in dense layouts.
   * @default 'medium'
   */
  size?: 'small' | 'medium'
  /** @deprecated Use `variant` instead. */
  danger?: boolean
  /** @deprecated */
  inactive?: boolean
  /**
   * The number of items.
   * @defaultValue 0
   */
  count?: number
  /**
   * Called when the button is pressed.
   * @example
   * <Button onPress={() => {
   *   save()
   * }} />
   * @see {@link https://primer.style/button | Button docs}
   * @alpha
   */
  onPress?: () => void
  // A line comment is not JSDoc.
  block?: boolean
  /* A block comment is not JSDoc. */
  loading?: boolean
}

export const T = ({ size = 'large', variant = 'primary' }: Props) => (
  <button data-size={size} data-variant={variant} />
)
