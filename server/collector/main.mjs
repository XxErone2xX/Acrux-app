import { collector } from "./service.mjs";

process.umask(0o077);
const receiver = collector("/data");
receiver.listen(9842, "0.0.0.0");
for (const signal of ["SIGTERM", "SIGINT"]) process.once(signal, () => receiver.close());
