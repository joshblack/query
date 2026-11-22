interface Props {
  count: number
  label?: string
}

export const T = ({ count }: Props) => <span>{count}</span>
