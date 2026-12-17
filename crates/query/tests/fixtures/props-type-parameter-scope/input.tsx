type Shared = { id: string }

type Base = Shared

type Props<Shared> = Base & { value: Shared }

export const T = ({ value }: Props<string>) => <span>{value}</span>
