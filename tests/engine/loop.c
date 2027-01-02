// loop SCRIPT WASM CALLS ROUNDS : runs near in JavaScriptCore itself, a new module each round, as a page that is opened anew
#define _GNU_SOURCE
#include <JavaScriptCore/JavaScript.h>
#include <dlfcn.h>
#include <signal.h>
#include <ucontext.h>
#include <unistd.h>
#include <jsc/jsc.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static void hold(gpointer p) { (void)p; }
static void say(const char *s) { fputs(s, stdout); fputc('\n', stdout); fflush(stdout); }
static char *read_all(const char *p, gsize *n) { char *c; if (!g_file_get_contents(p, &c, n, NULL)) exit(9); return c; }
static void nap(int ms) { g_usleep(ms * 1000); }
static double now(void) { return g_get_monotonic_time() / 1000.0; }
// JavaScriptCore asks this one when a fault is none of its own
static void place(const char *what, void *at) {
  Dl_info d; char line[400]; int n;
  if (dladdr(at, &d) && d.dli_fbase) n = snprintf(line, sizeof line, "%s %p = %s+0x%lx (%s)\n", what, at, strrchr(d.dli_fname, '/') ? strrchr(d.dli_fname, '/') + 1 : d.dli_fname, (long)((char *)at - (char *)d.dli_fbase), d.dli_sname ? d.dli_sname : "?");
  else n = snprintf(line, sizeof line, "%s %p = made while running\n", what, at);
  (void)!write(1, line, n);
}
static void fault(int sig, siginfo_t *i, void *u) {
  greg_t *r = ((ucontext_t *)u)->uc_mcontext.gregs; char line[200];
  int n = snprintf(line, sizeof line, "FAULT signal %d at %p, thread %d of %d\n", sig, i->si_addr, gettid(), getpid());
  (void)!write(1, line, n);
  place("ip", (void *)r[REG_RIP]);
  n = snprintf(line, sizeof line, "sp %llx bp %llx bx %llx r12 %llx r13 %llx r14 %llx r15 %llx\n", r[REG_RSP], r[REG_RBP], r[REG_RBX], r[REG_R12], r[REG_R13], r[REG_R14], r[REG_R15]);
  (void)!write(1, line, n);
  long long sp = r[REG_RSP], at15 = r[REG_R15];
  if (!(at15 & 7) && at15 > sp - 4096 && at15 < sp + (1 << 20)) // it is on the stack: what is there
    for (int k = -4; k < 12; k++) { n = snprintf(line, sizeof line, "  r15%+d: %llx\n", k * 8, ((long long *)at15)[k]); (void)!write(1, line, n); }
  void **frame = (void **)r[REG_RBP];
  for (int k = 0; k < 24 && frame && !((long)frame & 7) && (char *)frame > (char *)r[REG_RSP] - 4096 && (char *)frame < (char *)r[REG_RSP] + (1 << 22); k++) { place("from", frame[1]); frame = (void **)frame[0]; }
  signal(sig, SIG_DFL); raise(sig);
}
int main(int argc, char **argv) {
  struct sigaction a = { .sa_sigaction = fault, .sa_flags = SA_SIGINFO | SA_ONSTACK };
  sigaction(SIGSEGV, &a, NULL); sigaction(SIGBUS, &a, NULL); sigaction(SIGILL, &a, NULL); sigaction(SIGTRAP, &a, NULL);
  gsize n, m, k;
  char *script = read_all(argv[1], &n), *wasm = read_all(argv[2], &m), *calls = read_all(argv[3], &k);
  JSCContext *c = jsc_context_new();
  jsc_context_set_value(c, "print", jsc_value_new_function(c, "print", G_CALLBACK(say), NULL, NULL, G_TYPE_NONE, 1, G_TYPE_STRING));
  jsc_context_set_value(c, "nap", jsc_value_new_function(c, "nap", G_CALLBACK(nap), NULL, NULL, G_TYPE_NONE, 1, G_TYPE_INT));
  jsc_context_set_value(c, "now", jsc_value_new_function(c, "now", G_CALLBACK(now), NULL, NULL, G_TYPE_DOUBLE, 0));
  jsc_context_set_value(c, "WASM", jsc_value_new_array_buffer(c, wasm, m, hold, NULL));
  jsc_context_set_value(c, "CALLS", jsc_value_new_string(c, calls));
  jsc_context_set_value(c, "ROUNDS", jsc_value_new_number(c, atoi(argv[4])));
  jsc_context_evaluate(c, script, n);
  JSCException *e = jsc_context_get_exception(c);
  if (e) { printf("error: %s\n", jsc_exception_report(e)); return 1; }
  return 0;
}
