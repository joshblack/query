import { memo, type FC, type MemoExoticComponent } from 'react'

type Props = {
  label: string
}

const Inner: FC<Props> = ({ label }) => <span>{label}</span>

export const T = memo(({ label }: Props) => <Inner label={label} />) as MemoExoticComponent<typeof Inner>
