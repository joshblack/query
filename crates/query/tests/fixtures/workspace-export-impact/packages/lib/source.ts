export function format(value: string) {
  return value.trim();
}

export const limit = 10;

export type Options = {
  value: string;
};

export default function create() {
  return {value: ""};
}
