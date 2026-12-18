import { registerApp } from './register'
import { T1 } from './t1'

const T2 = () => <div />
const T3 = () => <div />

registerApp('t', () => T1)

export const t = { component: T2 }
