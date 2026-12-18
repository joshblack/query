const T5 = () => <div />
const T4 = () => <T5 />
const t3 = [T4]
const t2 = {
  t3,
  get t1() {
    return t1
  },
}
const t1 = [t2]
const T2 = () => <>{t1.length}</>
const T3 = () => <>{t2.t3.length}</>

export const T1 = () => (
  <>
    <T2 />
    <T3 />
  </>
)
