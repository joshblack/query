export function App({ go, name }: { go: () => void; name: string }) {
  return (
    <Button
      size={'small'}
      count={3}
      block={false}
      offset={-1.5}
      label={`Save`}
      tone={'danger' as const}
      title={`Hi ${name}`}
      onClick={go}
    />
  )
}

function Button(_props: object) {
  return null
}
