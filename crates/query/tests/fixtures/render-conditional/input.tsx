import * as Menu from './menu'

export const T = ({ open, title }: { open: boolean; title?: string }) =>
  open ? <Menu.Item>{title && <strong>{title}</strong>}</Menu.Item> : title && <span>{title}</span>
