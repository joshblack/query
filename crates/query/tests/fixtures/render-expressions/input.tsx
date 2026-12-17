export const T = ({ ready, label }: { ready: boolean; label: string }) =>
  <section title={label}>{label}{ready ? <strong>{label}</strong> : <em />}{ready && <small />}</section>
