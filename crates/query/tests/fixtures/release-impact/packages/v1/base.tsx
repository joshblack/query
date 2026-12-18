import { Button as LocalButton } from "@fixture/ui/controls";

export { LocalButton as PublicButton };

export function Wrapper() {
  return (
    <>
      <LocalButton variant="primary" />
      <LocalButton />
    </>
  );
}
