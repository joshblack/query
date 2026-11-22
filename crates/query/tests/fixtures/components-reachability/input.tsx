export function T1() {
  return <T3 visible />
}

const T2 = () => <></>
const T3 = (visible: boolean) => {
  if (visible) return <T2 />
  return null
}

const T4 = () => <T1 />
