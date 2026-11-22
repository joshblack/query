import type { BaseProps } from './base'

interface LocalProps extends BaseProps {
  disabled?: boolean
}

type Props = LocalProps & {
  count: number
}

export const T = ({ label }: Props) => <span>{label}</span>
