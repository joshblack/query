import * as React from 'react'

type Props = {
  label: string
}

export const T = (({ label }) => <span>{label}</span>) as React.FC<Props>
