import * as tools from "./barrel";
import type {Options} from "./barrel";

export function run(options: Options) {
  return tools.clean(options.value).slice(0, tools.limit);
}
