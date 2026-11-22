import { memo } from 'react'

const T2 = () => <T1 />
const T3 = () => <span />
const T4 = memo(T3)
const T6 = () => <em />
const T7 = () => <strong />
const select = () => T6

export const T1 = () => <T2 render={select()} fallback={T7} />
export const T5 = memo(T4)
