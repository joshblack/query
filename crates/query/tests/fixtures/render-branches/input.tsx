export const T = ({ value }: { value?: string }) => {
  if (value === undefined) return null
  if (value === '') return <em />
  return <><span title={value}>{value}</span></>
}
