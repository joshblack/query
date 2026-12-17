import * as React from 'react'
import type { ComponentPropsWithoutRef } from 'react'

type LinkProps = ComponentPropsWithoutRef<'a'> & {
  href: string
}

type Props = React.ComponentPropsWithoutRef<'button'> & {
  variant?: 'primary' | 'danger'
} & LinkProps

export const T = ({ variant }: Props) => <button data-variant={variant} />
