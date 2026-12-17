import * as React from 'react'

type Props = {
  label: string
}

type CastProps = {
  disabled?: boolean
}

export const T = ((props: Props) => <span>{props.label}</span>) as unknown as React.ComponentType<CastProps>
