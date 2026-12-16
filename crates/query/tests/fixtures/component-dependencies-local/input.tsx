export function T1() {
  return <><T2 /><T3 /></>
}

function T2() {
  return <T3 />
}

function T3() {
  return <><T1 /><T4 /></>
}

function T4() {
  return <div />
}

function T5() {
  return <div />
}
