import { memo } from 'some-library'
import { routes } from './routes'
import { T5 } from './t5'

const T2 = () => <div />
const T3 = () => <div />
const T4 = () => <div />
const T6 = memo(T4)
const T7 = Object.assign(T5, { Item: T3 })
const t8 = { t2: T2 }

export const T1 = ({ name }: { name: 't2' }) => {
  const T = t8[name]
  return (
    <>
      <T />
      <T6 />
      <T7 />
      {routes.length}
    </>
  )
}
