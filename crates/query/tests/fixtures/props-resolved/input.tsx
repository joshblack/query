import type { BaseProps } from './base'

type Size = 'small' | 'large'

type Props = Omit<BaseProps, 'hidden'> & {
  size?: Size
}

export const T = ({ label }: Props) => <span>{label}</span>
