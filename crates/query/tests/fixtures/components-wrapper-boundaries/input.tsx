import { forwardRef, memo, type memo as typeMemo } from 'react'

export default function () { return <div /> }
export const T = memo(forwardRef(() => <div />))
export const Cycle = memo(Forward)
const Forward = memo(Cycle)
export const TypeOnly = typeMemo(() => <div />)
export const Annotation = (): JSX.Element | null => null
