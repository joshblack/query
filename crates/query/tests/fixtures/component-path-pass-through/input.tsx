import { routes } from './routes'
import { Leaf } from './leaf'

const Middle = () => <Leaf />
const pages = { routes }

export const Root = () => (
  <>
    <Middle />
    {Object.keys(pages).length}
  </>
)
