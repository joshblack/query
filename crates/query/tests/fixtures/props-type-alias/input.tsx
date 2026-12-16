type Props = {
  label?: string
}

export const T = ({ label: text = 'Save' }: Props) => <button>{text}</button>
