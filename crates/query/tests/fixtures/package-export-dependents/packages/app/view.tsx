import { Forwarded as LocalButton, Dialog } from "../../barrel";
export { LocalButton as PublicButton };
export function View() {
  return <LocalButton />;
}
export function NotUsingButton() {
  return <Dialog />;
}
