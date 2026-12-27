// The import tests' shared step. Not part of the app: only tests import it.

import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ImportLab } from "@/features/labs/import-lab";
import { Toaster } from "@/components/ui/toaster";
import { flush } from "@/test/ui";

/** Renders the Import button with the toaster and clicks it: the test's folder picker answers. */
export async function importThroughButton() {
  const user = userEvent.setup();
  render(
    <>
      <ImportLab />
      <Toaster />
    </>,
  );
  await user.click(screen.getByRole("button", { name: /Import a lab/ }));
  await flush();
  return user;
}
