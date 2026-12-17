interface Base {
  size: number
  /** The tone. */
  tone?: string
}

interface Override extends Base {
  size?: 1 | 2
  onChange(value: string): void
  onChange(value: number): void
}

type Props = Override & {
  size: number | string
  tone?: string
  label: string
} & {
  label?: string
}

export const T = ({ label }: Props) => <span>{label}</span>
