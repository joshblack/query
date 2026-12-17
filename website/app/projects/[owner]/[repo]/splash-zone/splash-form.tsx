"use client";

import { Button, FormControl, TextInput } from "@primer/react";
import Form from "next/form";

export function SplashForm({
  action,
  target,
  packageName,
  prop,
}: {
  action: string;
  target: string;
  packageName: string;
  prop: string;
}) {
  return (
    <Form action={action} scroll={false} aria-label="Splash zone query">
      <div className="grid gap-3 md:grid-cols-[minmax(0,2fr)_minmax(0,1.5fr)_minmax(0,1fr)_auto] md:items-end">
        <FormControl required>
          <FormControl.Label>Component</FormControl.Label>
          <TextInput
            block
            key={target}
            name="target"
            defaultValue={target}
            placeholder="Button or src/button.tsx#Button"
          />
        </FormControl>
        <FormControl>
          <FormControl.Label>Package (optional)</FormControl.Label>
          <TextInput
            block
            key={packageName}
            name="package"
            defaultValue={packageName}
            placeholder="@org/ui"
          />
        </FormControl>
        <FormControl>
          <FormControl.Label>Prop (optional)</FormControl.Label>
          <TextInput block key={prop} name="prop" defaultValue={prop} placeholder="size" />
        </FormControl>
        <Button type="submit">Find affected components</Button>
      </div>
    </Form>
  );
}
