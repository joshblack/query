import { ActionList, Button as PrimaryButton, type ButtonProps } from "@fixture/ui";
import * as Icons from "@fixture/icons";

export function Menu(props: ButtonProps) {
  return (
    <>
      <ActionList.Item disabled />
      <PrimaryButton {...props} />
    </>
  );
}

export const icon = <Icons.CheckIcon size={16} />;
