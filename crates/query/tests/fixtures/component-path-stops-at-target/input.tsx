import { Broken } from './broken'

const Target = () => <div />
const A = () => <Target />
const Z = () => <Broken />

export const Root = () => (
  <>
    <A />
    <Z />
  </>
)
