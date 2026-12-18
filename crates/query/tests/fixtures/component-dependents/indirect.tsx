import { Sidebar, Toolbar } from "./direct";

export function Screen() {
  return (
    <>
      <Toolbar />
      <Sidebar />
    </>
  );
}

export function App() {
  return <Screen />;
}
