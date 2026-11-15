import { Toaster } from "react-hot-toast";

export { default as toast } from "react-hot-toast";

/** Results and errors surface here; they never block the page. */
export function AppToaster() {
  return (
    <Toaster
      position="bottom-right"
      gutter={8}
      containerClassName="toaster"
      toastOptions={{
        className: "toast",
        duration: 4000,
        error: { duration: 7000, className: "toast toast-error" },
        success: { className: "toast toast-success" },
        style: {},
      }}
    />
  );
}
