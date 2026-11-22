export function T1(props: { hidden: boolean }) {
  return <section aria-label="Example" {...props} hidden={false}><T2 />Text</section>
}

function T2() {
  return <div />
}
