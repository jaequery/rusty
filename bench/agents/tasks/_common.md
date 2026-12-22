You are in a new {{framework}} project, just created with the framework's standard starter. Build the
app described below in this project, with {{framework}}. Work on your own until it is finished: nobody can
answer questions. Stop when you believe every requirement is met.

# How the app will be checked

- It is built with the framework's standard production build command and started with its standard
  production start command, on a port the checker chooses, at `http://localhost:<port>`.
- `SESSION_SECRET` and `RUSTY_SECRET` are both set to random 64-character strings, for the build and for the
  server. Nothing else is configured, and no other service is running.
- Before the build, every `*.db`, `*.sqlite` and `*.sqlite3` file in the project is deleted (with its `-wal`,
  `-shm` and `-journal` files). An app that needs a database must create it, with its tables, without any manual step.
- It is then used from outside: plain HTTP requests, and Chromium with JavaScript on. URLs, form field names,
  `data-testid` values and quoted texts below must match exactly. Everything else, including the design,
  is up to you.
- You may change or remove any page of the starter. Do not deploy anything.

# The app

