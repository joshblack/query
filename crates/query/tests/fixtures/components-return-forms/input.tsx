export default function T5() { return <div /> }
export const T4 = function () { return <div /> }
export const T3 = (flag: boolean) => flag ? null : <div />
export const T2 = () => [null, <div />]
export const T1 = () => (0, <div />)
export const NotAComponent = () => (<div />, 0)
