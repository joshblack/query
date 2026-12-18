const Leaf = () => <div />
const A = () => <Leaf />
const B = () => <Leaf />
const pages = { A }

export const Root = () => (
  <>
    <B />
    {Object.keys(pages).length}
  </>
)
