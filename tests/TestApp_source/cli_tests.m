/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */

// This file contains the command-line automated tests. tests/integration.rs
// runs these automatically.

#include <CoreFoundation/CFArray.h>
#include <CoreFoundation/CFBase.h>
#include <CoreFoundation/CFBundle.h>
#include <CoreFoundation/CFDictionary.h>
#include <CoreFoundation/CFNumber.h>
#include <CoreFoundation/CFString.h>
#include <CoreFoundation/CFURL.h>
#include <arpa/inet.h>
#include <dirent.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <fenv.h>
#include <fnmatch.h>
#include <glob.h>
#include <libgen.h>
#include <locale.h>
#include <mach/kern_return.h>
#include <mach/thread_info.h>
#include <malloc/malloc.h>
#include <math.h>
#include <netdb.h>
#include <pthread.h>
#include <semaphore.h>
#include <setjmp.h>
#include <signal.h>
#include <stdarg.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/sysctl.h>
#include <sys/time.h>
#include <sys/types.h>
#include <sys/utsname.h>
#include <time.h>
#include <unistd.h>
#include <wchar.h>

#import "SyncTester.h"

// TODO: include from <mach/thread_act.h> once available in the common-sdk
extern kern_return_t thread_suspend(mach_port_t target_act);
extern kern_return_t thread_resume(mach_port_t target_act);
extern kern_return_t thread_info(mach_port_t target_act, natural_t flavor,
                                 integer_t *thread_info_out,
                                 natural_t *thread_info_out_cnt);

// Declare test functions from other files.

int test_AutoreleasePool(void);         // AutoReleasePoolTest.m
int test_CGAffineTransform(void);       // CGAffineTransform.c
int test_RespondsToSelector(void);      // RespondsToSelector.m
int test_class_getInstanceMethod(void); // RespondsToSelector.m
int test_Initialize(void);              // Initialize.m

#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
int test_cpp_virtual_inheritance(void); // CppVirtualInheritance.cpp
#endif

// === Main code ===

int test_CGGeometry() {
  CGRect testRect;
  testRect.origin.x = 2.0;
  testRect.origin.y = 3.0;
  testRect.size.width = 100.0;
  testRect.size.height = 200.0;

  if (!(CGRectGetMinX(testRect) == testRect.origin.x &&
        CGRectGetMinX(testRect) == 2.0))
    return -1;
  if (!(CGRectGetMaxX(testRect) == testRect.origin.x + testRect.size.width &&
        CGRectGetMaxX(testRect) == 102.0))
    return -2;

  if (!(CGRectGetMinY(testRect) == testRect.origin.y &&
        CGRectGetMinY(testRect) == 3.0))
    return -3;

  if (!(CGRectGetMaxY(testRect) == testRect.origin.y + testRect.size.height &&
        CGRectGetMaxY(testRect) == 203.0))
    return -4;

  if (!(CGRectGetHeight(testRect) == testRect.size.height))
    return -5;

  if (!(CGRectGetWidth(testRect) == testRect.size.width))
    return -6;

  return 0;
}

int int_compar(const void *a, const void *b) { return *(int *)a - *(int *)b; }

int sort_and_check(int nel, int *arr, int *expected_arr) {
  qsort(arr, nel, sizeof(int), &int_compar);
  return memcmp(arr, expected_arr, nel * sizeof(int));
}

int test_qsort() {
  // empty
  int res = sort_and_check(0, (int[]){}, (int[]){});
  if (res != 0)
    return -1;
  // one element
  res = sort_and_check(1, (int[]){42}, (int[]){42});
  if (res != 0)
    return -1;
  // even size
  res = sort_and_check(4, (int[]){4, 3, 2, 1}, (int[]){1, 2, 3, 4});
  if (res != 0)
    return -1;
  // odd size
  res =
      sort_and_check(5, (int[]){1, -1, 2, 1024, 4}, (int[]){-1, 1, 2, 4, 1024});
  if (res != 0)
    return -1;
  return 0;
}

char *str_format(const char *format, ...) {
  char *str = malloc(256);
  if (str == NULL) {
    exit(EXIT_FAILURE);
  }
  va_list args;
  va_start(args, format);
  vsnprintf(str, 256, format, args);
  va_end(args);
  return str;
}

int test_vsnprintf() {
  char *str;

  // Test %s
  str = str_format("%s", "test");
  if (strcmp(str, "test") != 0) {
    free(str);
    return -1;
  }
  free(str);
  // Test %s NULL
  str = str_format("%s", NULL);
  if (strcmp(str, "(null)") != 0) {
    free(str);
    return -2;
  }
  free(str);
  // Test % without a specifier
  str = str_format("abc%");
  if (strcmp(str, "abc") != 0) {
    free(str);
    return -3;
  }
  free(str);
  // Test %Lf (long double is double on ARM)
  str = str_format("%.2Lf", (long double)1.5);
  if (strcmp(str, "1.50") != 0) {
    free(str);
    return -30;
  }
  free(str);
  // Test %@, which C's printf prints as is
  str = str_format("a %@ b %d", 1);
  if (strcmp(str, "a @ b 1") != 0) {
    free(str);
    return -60;
  }
  free(str);
  // Test %x
  str = str_format("%x", 2042);
  if (strcmp(str, "7fa") != 0) {
    free(str);
    return -4;
  }
  free(str);
  str = str_format("0x%08x", 184638698);
  if (strcmp(str, "0x0b015cea") != 0) {
    free(str);
    return -5;
  }
  free(str);
  // Test %d
  str = str_format("%d|%8d|%08d|%.d|%8.d|%.3d|%8.3d|%08.3d|%*d|%0*d", 5, 5, 5,
                   5, 5, 5, 5, 5, 8, 5, 8, 5);
  if (strcmp(str, "5|       5|00000005|5|       5|005|     005|     005|       "
                  "5|00000005") != 0) {
    free(str);
    return -6;
  }
  free(str);
  // Test %d with alternative form
  str = str_format("%#.2d", 5);
  if (strcmp(str, "05") != 0) {
    free(str);
    return -7;
  }
  free(str);
  // Test %f
  str = str_format("%f|%8f|%08f|%.f|%8.f|%.3f|%8.3f|%08.3f|%*f|%0*f", 10.12345,
                   10.12345, 10.12345, 10.12345, 10.12345, 10.12345, 10.12345,
                   10.12345, 8, 10.12345, 8, 10.12345);
  if (strcmp(str, "10.123450|10.123450|10.123450|10|      10|10.123|  "
                  "10.123|0010.123|10.123450|10.123450") != 0) {
    free(str);
    return -8;
  }
  free(str);
  str = str_format("%f|%8f|%08f|%.f|%8.f|%.3f|%8.3f|%08.3f|%*f|%0*f", -10.12345,
                   -10.12345, -10.12345, -10.12345, -10.12345, -10.12345,
                   -10.12345, -10.12345, 8, -10.12345, 8, -10.12345);
  if (strcmp(str, "-10.123450|-10.123450|-10.123450|-10|     -10|-10.123| "
                  "-10.123|-010.123|-10.123450|-10.123450") != 0) {
    free(str);
    return -9;
  }
  free(str);
  // Test %e
  str = str_format("%e|%8e|%08e|%.e|%8.e|%.3e|%8.3e|%08.3e|%*e|%0*e", 10.12345,
                   10.12345, 10.12345, 10.12345, 10.12345, 10.12345, 10.12345,
                   10.12345, 8, 10.12345, 8, 10.12345);
  if (strcmp(str,
             "1.012345e+01|1.012345e+01|1.012345e+01|1e+01|   "
             "1e+01|1.012e+01|1.012e+01|1.012e+01|1.012345e+01|1.012345e+01") !=
      0) {
    free(str);
    return -10;
  }
  free(str);
  str = str_format("%e|%8e|%08e|%.e|%8.e|%.3e|%8.3e|%08.3e|%*e|%0*e", -10.12345,
                   -10.12345, -10.12345, -10.12345, -10.12345, -10.12345,
                   -10.12345, -10.12345, 8, -10.12345, 8, -10.12345);
  if (strcmp(str, "-1.012345e+01|-1.012345e+01|-1.012345e+01|-1e+01|  "
                  "-1e+01|-1.012e+01|-1.012e+01|-1.012e+01|-1.012345e+01|-1."
                  "012345e+01") != 0) {
    free(str);
    return -11;
  }
  free(str);
  // Test %g
  str = str_format("%g|%8g|%08g|%.g|%8.g|%.3g|%8.3g|%08.3g|%*g|%0*g", 10.12345,
                   10.12345, 10.12345, 10.12345, 10.12345, 10.12345, 10.12345,
                   10.12345, 8, 10.12345, 8, 10.12345);
  if (strcmp(str, "10.1235| 10.1235|010.1235|1e+01|   1e+01|10.1|    "
                  "10.1|000010.1| 10.1235|010.1235") != 0) {
    free(str);
    return -12;
  }
  free(str);
  str = str_format("%g|%8g|%08g|%.g|%8.g|%.3g|%8.3g|%08.3g|%*g|%0*g", -10.12345,
                   -10.12345, -10.12345, -10.12345, -10.12345, -10.12345,
                   -10.12345, -10.12345, 8, -10.12345, 8, -10.12345);
  if (strcmp(str, "-10.1235|-10.1235|-10.1235|-1e+01|  -1e+01|-10.1|   "
                  "-10.1|-00010.1|-10.1235|-10.1235") != 0) {
    free(str);
    return -13;
  }
  free(str);
  // %g's exponent form drops trailing zeros too
  str = str_format("%g|%9g", 0.0000000001, 0.0000000001);
  if (strcmp(str, "1e-10|    1e-10") != 0) {
    free(str);
    return -61;
  }
  free(str);
  // Upper-case %G, %E and %F
  str = str_format("%G|%G|%E|%F", 10.12345, 0.0000000001, 1.5, 2.5);
  if (strcmp(str, "10.1235|1E-10|1.500000E+00|2.500000") != 0) {
    free(str);
    return -62;
  }
  free(str);
  str = str_format("%f|%8f|%08f|%.f|%8.f|%.3f|%8.3f|%08.3f|%*f|%0*f", -10.12345,
                   -10.12345, -10.12345, -10.12345, -10.12345, -10.12345,
                   -10.12345, -10.12345, 8, -10.12345, 8, -10.12345);
  if (strcmp(str, "-10.123450|-10.123450|-10.123450|-10|     -10|-10.123| "
                  "-10.123|-010.123|-10.123450|-10.123450") != 0) {
    free(str);
    return -14;
  }
  free(str);
  // Test %e
  str = str_format("%e|%8e|%08e|%.e|%8.e|%.3e|%8.3e|%08.3e|%*e|%0*e", 10.12345,
                   10.12345, 10.12345, 10.12345, 10.12345, 10.12345, 10.12345,
                   10.12345, 8, 10.12345, 8, 10.12345);
  if (strcmp(str,
             "1.012345e+01|1.012345e+01|1.012345e+01|1e+01|   "
             "1e+01|1.012e+01|1.012e+01|1.012e+01|1.012345e+01|1.012345e+01") !=
      0) {
    free(str);
    return -15;
  }
  free(str);
  str = str_format("%e|%8e|%08e|%.e|%8.e|%.3e|%8.3e|%08.3e|%*e|%0*e", -10.12345,
                   -10.12345, -10.12345, -10.12345, -10.12345, -10.12345,
                   -10.12345, -10.12345, 8, -10.12345, 8, -10.12345);
  if (strcmp(str, "-1.012345e+01|-1.012345e+01|-1.012345e+01|-1e+01|  "
                  "-1e+01|-1.012e+01|-1.012e+01|-1.012e+01|-1.012345e+01|-1."
                  "012345e+01") != 0) {
    free(str);
    return -16;
  }
  free(str);
  str = str_format("%e|%8e|%08e|%.e|%8.e|%.3e|%8.3e|%08.3e|%*e|%0*e", 0.0, 0.0,
                   0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 16, 0.0, 16, 0.0);
  if (strcmp(str, "0.000000e+00|0.000000e+00|0.000000e+00|0e+00|   "
                  "0e+00|0.000e+00|0.000e+00|0.000e+00|    "
                  "0.000000e+00|00000.000000e+00") != 0) {
    free(str);
    return -17;
  }
  free(str);
  // Test %g
  str = str_format("%g|%8g|%08g|%.g|%8.g|%.3g|%8.3g|%08.3g|%*g|%0*g", 10.12345,
                   10.12345, 10.12345, 10.12345, 10.12345, 10.12345, 10.12345,
                   10.12345, 8, 10.12345, 8, 10.12345);
  if (strcmp(str, "10.1235| 10.1235|010.1235|1e+01|   1e+01|10.1|    "
                  "10.1|000010.1| 10.1235|010.1235") != 0) {
    free(str);
    return -18;
  }
  free(str);
  str = str_format("%g|%8g|%08g|%.g|%8.g|%.3g|%8.3g|%08.3g|%*g|%0*g", -10.12345,
                   -10.12345, -10.12345, -10.12345, -10.12345, -10.12345,
                   -10.12345, -10.12345, 8, -10.12345, 8, -10.12345);
  if (strcmp(str, "-10.1235|-10.1235|-10.1235|-1e+01|  -1e+01|-10.1|   "
                  "-10.1|-00010.1|-10.1235|-10.1235") != 0) {
    free(str);
    return -19;
  }
  free(str);
  str = str_format("%g|%8g|%08g|%.g|%8.g|%.3g|%8.3g|%08.3g|%*g|%0*g", 0.0, 0.0,
                   0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 16, 0.0, 16, 0.0);
  if (strcmp(
          str,
          "0|       0|00000000|0|       0|0|       0|00000000|               "
          "0|0000000000000000") != 0) {
    free(str);
    return -20;
  }
  free(str);
  // Test %g with trailing zeros
  str = str_format("%.14g", 1.0);
  if (strcmp(str, "1") != 0) {
    free(str);
    return -21;
  }
  free(str);
  // Test %g with big number
  str = str_format("%.14g", 10000000000.0);
  if (strcmp(str, "10000000000") != 0) {
    free(str);
    return -22;
  }
  free(str);
  // Test %g with a precision argument
  str = str_format("%.*g", 4, 10.234);
  if (strcmp(str, "10.23") != 0) {
    free(str);
    return -23;
  }
  free(str);
  // Test length modifiers
  str = str_format("%d %ld %lld %qd %u %lu %llu %qu", 10, 100, 4294967296,
                   4294967296, 10, 100, 4294967296, 4294967296);
  if (strcmp(str,
             "10 100 4294967296 4294967296 10 100 4294967296 4294967296") !=
      0) {
    free(str);
    return -24;
  }
  free(str);
  // Test %.50s with a long string
  str = str_format("%.50s",
                   "ABCDEFGHIJKLMNOPQRSTUVWXYZABCDEFGHIJKLMNOPQRSTUVWXYZ");
  if (strcmp(str, "ABCDEFGHIJKLMNOPQRSTUVWXYZABCDEFGHIJKLMNOPQRSTUVWX") != 0) {
    free(str);
    return -25;
  }
  free(str);
  // Test precision for %x
  str = str_format("%.8x-%.8x-%.2x", 10, 9999999, 9999999);
  if (strcmp(str, "0000000a-0098967f-98967f") != 0) {
    free(str);
    return -26;
  }
  free(str);
  // Test unknown specifier skip
  str = str_format("%I");
  if (strcmp(str, "I") != 0) {
    free(str);
    return -27;
  }
  free(str);
  // Test %s with padding
  const char *s = "Hello";
  str = str_format("[%10s]", s);
  if (strcmp(str, "[     Hello]") != 0) {
    free(str);
    return -28;
  }
  free(str);
  str = str_format("[%-10s]", s);
  if (strcmp(str, "[Hello     ]") != 0) {
    free(str);
    return -29;
  }
  free(str);
  str = str_format("[%*s]", 10, s);
  if (strcmp(str, "[     Hello]") != 0) {
    free(str);
    return -30;
  }
  free(str);
  str = str_format("[%-*s]", 10, s);
  if (strcmp(str, "[Hello     ]") != 0) {
    free(str);
    return -31;
  }
  free(str);
  // Test %p with padding
  str = str_format("%90p", &str);
  if (strlen(str) != 90) {
    free(str);
    return -32;
  }
  free(str);
  // Test sign prepend
  str = str_format("%+08d", 31501);
  if (strcmp(str, "+0031501") != 0) {
    free(str);
    return -33;
  }
  free(str);
  str = str_format("%+08d", -31501);
  if (strcmp(str, "-0031501") != 0) {
    free(str);
    return -34;
  }
  free(str);
  str = str_format("%+d|%+d|%+5d|%+u|%05d", 7, 0, -7, 7, -42);
  if (strcmp(str, "+7|+0|   -7|7|-0042") != 0) {
    free(str);
    return -73;
  }
  free(str);
  // Test h length modifier (%hd, %hu, %hx, %ho)
  str = str_format("%hd", 42);
  if (strcmp(str, "42") != 0) {
    free(str);
    return -35;
  }
  free(str);
  str = str_format("%hd", -42);
  if (strcmp(str, "-42") != 0) {
    free(str);
    return -36;
  }
  free(str);
  // Truncation: 32768 wraps to -32768 as signed short
  str = str_format("%hd", 32768);
  if (strcmp(str, "-32768") != 0) {
    free(str);
    return -37;
  }
  free(str);
  // Truncation: 65535 is -1 as signed short
  str = str_format("%hd", 65535);
  if (strcmp(str, "-1") != 0) {
    free(str);
    return -38;
  }
  free(str);
  str = str_format("%hu", 65535);
  if (strcmp(str, "65535") != 0) {
    free(str);
    return -39;
  }
  free(str);
  // Truncation: 65536 wraps to 0 as unsigned short
  str = str_format("%hu", 65536);
  if (strcmp(str, "0") != 0) {
    free(str);
    return -40;
  }
  free(str);
  str = str_format("%hx", 0x1234);
  if (strcmp(str, "1234") != 0) {
    free(str);
    return -41;
  }
  free(str);
  // Truncation: upper bits dropped
  str = str_format("%hx", 0x12345);
  if (strcmp(str, "2345") != 0) {
    free(str);
    return -42;
  }
  free(str);
  // Test hh length modifier (%hhd, %hhu, %hhx, %hho)
  str = str_format("%hhd", 127);
  if (strcmp(str, "127") != 0) {
    free(str);
    return -43;
  }
  free(str);
  str = str_format("%hhd", -128);
  if (strcmp(str, "-128") != 0) {
    free(str);
    return -44;
  }
  free(str);
  // Truncation: 128 wraps to -128 as signed char
  str = str_format("%hhd", 128);
  if (strcmp(str, "-128") != 0) {
    free(str);
    return -45;
  }
  free(str);
  // Truncation: 255 is -1 as signed char
  str = str_format("%hhd", 255);
  if (strcmp(str, "-1") != 0) {
    free(str);
    return -46;
  }
  free(str);
  // Truncation: 256 wraps to 0
  str = str_format("%hhd", 256);
  if (strcmp(str, "0") != 0) {
    free(str);
    return -47;
  }
  free(str);
  str = str_format("%hhu", 255);
  if (strcmp(str, "255") != 0) {
    free(str);
    return -48;
  }
  free(str);
  // Truncation: 256 wraps to 0 as unsigned char
  str = str_format("%hhu", 256);
  if (strcmp(str, "0") != 0) {
    free(str);
    return -49;
  }
  free(str);
  // -1 as unsigned char is 255
  str = str_format("%hhu", -1);
  if (strcmp(str, "255") != 0) {
    free(str);
    return -50;
  }
  free(str);
  str = str_format("%hhx", 0xAB);
  if (strcmp(str, "ab") != 0) {
    free(str);
    return -51;
  }
  free(str);
  // Truncation: upper bits dropped
  str = str_format("%hhx", 0x1AB);
  if (strcmp(str, "ab") != 0) {
    free(str);
    return -52;
  }
  free(str);
  // Test %ls (wide string, C locale)
  str = str_format("%ls", L"hello");
  if (strcmp(str, "hello") != 0) {
    free(str);
    return -53;
  }
  free(str);
  // Test %ls with ASCII-only wide string
  str = str_format("%ls", L"foo bar");
  if (strcmp(str, "foo bar") != 0) {
    free(str);
    return -54;
  }
  free(str);
  // Test %ls with empty wide string
  str = str_format("%ls", L"");
  if (strcmp(str, "") != 0) {
    free(str);
    return -55;
  }
  free(str);
  // Test %ls NULL
  str = str_format("%ls", (wchar_t *)NULL);
  if (strcmp(str, "(null)") != 0) {
    free(str);
    return -56;
  }
  free(str);
  // Test %ls embedded in a larger format string
  str = str_format("pre-%ls-post", L"mid");
  if (strcmp(str, "pre-mid-post") != 0) {
    free(str);
    return -57;
  }
  free(str);
  // Test left-justification with the '-' flag
  str = str_format("[%-5d]", 42);
  if (strcmp(str, "[42   ]") != 0) {
    free(str);
    return -58;
  }
  free(str);
  str = str_format("[%-5d]", -42);
  if (strcmp(str, "[-42  ]") != 0) {
    free(str);
    return -59;
  }
  free(str);
  str = str_format("[%-05d]", 42);
  if (strcmp(str, "[42   ]") != 0) {
    free(str);
    return -60;
  }
  free(str);
  str = str_format("[%0-5d]", 42);
  if (strcmp(str, "[42   ]") != 0) {
    free(str);
    return -61;
  }
  free(str);
  str = str_format("[%-3d]", 12345);
  if (strcmp(str, "[12345]") != 0) {
    free(str);
    return -62;
  }
  free(str);
  str = str_format("[%*d]", -5, 42);
  if (strcmp(str, "[42   ]") != 0) {
    free(str);
    return -63;
  }
  free(str);
  str = str_format("[%-6u]", 7u);
  if (strcmp(str, "[7     ]") != 0) {
    free(str);
    return -64;
  }
  free(str);
  str = str_format("[%-6x]", 255);
  if (strcmp(str, "[ff    ]") != 0) {
    free(str);
    return -65;
  }
  free(str);
  str = str_format("[%-6X]", 255);
  if (strcmp(str, "[FF    ]") != 0) {
    free(str);
    return -66;
  }
  free(str);
  str = str_format("[%-4c]", 'A');
  if (strcmp(str, "[A   ]") != 0) {
    free(str);
    return -67;
  }
  free(str);
  str = str_format("[%-8.3f]", 3.14159);
  if (strcmp(str, "[3.142   ]") != 0) {
    free(str);
    return -68;
  }
  free(str);
  str = str_format("[%-10.2e]", 1234.5);
  if (strcmp(str, "[1.23e+03  ]") != 0) {
    free(str);
    return -69;
  }
  free(str);
  str = str_format("[%-6g]", 0.5);
  if (strcmp(str, "[0.5   ]") != 0) {
    free(str);
    return -70;
  }
  free(str);
  str = str_format("[%-10.3s]", "Hello");
  if (strcmp(str, "[Hel       ]") != 0) {
    free(str);
    return -71;
  }
  free(str);
  // The alternative form keeps the point with no digits after it
  str = str_format("%#.0f|%#.0e|%#6.0f|%#.f", 3.0, 300.0, 3.0, 2.0);
  if (strcmp(str, "3.|3.e+02|    3.|2.") != 0) {
    free(str);
    return -72;
  }
  free(str);

  return 0;
}

int test_NSObject_self() {
  if ((Class)[NSObject self] != [NSObject class])
    return -1;
  NSObject *obj = [NSObject new];
  id result = [obj self];
  [obj release];
  if (result != obj)
    return -2;
  // NSObject is the root class.
  if ([NSObject superclass] != nil ||
      [NSMutableArray superclass] != [NSArray class])
    return -3;
  NSMutableArray *array = [NSMutableArray new];
  Class superclass = [array superclass];
  [array release];
  // NSMutableArray's private subclasses vary, but are all mutable arrays.
  return [superclass isSubclassOfClass:[NSArray class]] ? 0 : -4;
}

@interface PropertyListTest : NSObject {
  int _count;
  id _obj;
}
@property(nonatomic) int count;
@property(nonatomic, retain) id obj;
@end

@implementation PropertyListTest
@synthesize count = _count;
@synthesize obj = _obj;
@end

@interface NoPropertiesTest : NSObject
@end

@implementation NoPropertiesTest
@end

int test_class_copyPropertyList() {
  unsigned int count = 0;
  objc_property_t *list =
      class_copyPropertyList([PropertyListTest class], &count);
  if (list == NULL || count != 2)
    return -1;
  int found = 0;
  for (unsigned int i = 0; i < count; i++) {
    const char *name = property_getName(list[i]);
    const char *attributes = property_getAttributes(list[i]);
    if (strcmp(name, "count") == 0 && strcmp(attributes, "Ti,N,V_count") == 0)
      found |= 1;
    else if (strcmp(name, "obj") == 0 &&
             strcmp(attributes, "T@,&,N,V_obj") == 0)
      found |= 2;
  }
  int res = found == 3 && list[count] == NULL ? 0 : -2;
  free(list);

  // A class without properties.
  count = 1;
  list = class_copyPropertyList([NoPropertiesTest class], &count);
  if (res == 0 && count != 0)
    res = -3;
  free(list);
  return res;
}

@interface KVCGetterTest : NSObject {
  int _count;
  float _ratio;
  id _name;
}
- (int)count;
- (BOOL)isEnabled;
@end

@implementation KVCGetterTest
- (instancetype)init {
  if ((self = [super init])) {
    _count = 3;
    _ratio = 1.5;
  }
  return self;
}
- (int)count {
  return 7;
}
- (BOOL)isEnabled {
  return YES;
}
@end

int test_statfs() {
  // Any existing path works, not just ones in Documents.
  struct statfs buf;
  if (statfs([NSHomeDirectory() UTF8String], &buf) != 0 || buf.f_bsize == 0)
    return -1;
  errno = 0;
  if (statfs("/does/not/exist", &buf) != -1 || errno != ENOENT)
    return -2;
  return 0;
}

int test_Foundation_constants() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  int res = 0;
  if (![NSURLErrorDomain
          isEqualToString:[NSString stringWithUTF8String:"NSURLErrorDomain"]] ||
      ![NSUnderlyingErrorKey
          isEqualToString:[NSString stringWithUTF8String:"NSUnderlyingError"]])
    res = -1;
  // iPhone OS 2.0 is 678.24; later versions are higher.
  if (res == 0 && NSFoundationVersionNumber < 678.24)
    res = -2;
  NSDictionary *attrs = [[NSFileManager defaultManager]
      attributesOfFileSystemForPath:NSHomeDirectory()
                              error:NULL];
  NSNumber *size = [attrs objectForKey:NSFileSystemSize];
  NSNumber *free = [attrs objectForKey:NSFileSystemFreeSize];
  if (res == 0 && (size == nil || free == nil ||
                   [size unsignedLongLongValue] < [free unsignedLongLongValue]))
    res = -3;
  [pool drain];
  return res;
}

static CFComparisonResult compare_ints(const void *a, const void *b,
                                       void *context) {
  long x = (long)a, y = (long)b;
  return x < y ? kCFCompareLessThan
               : (x > y ? kCFCompareGreaterThan : kCFCompareEqualTo);
}

int test_CFArray_sort_and_copy() {
  // With NULL callbacks, the values needn't be objects.
  CFMutableArrayRef array = CFArrayCreateMutable(NULL, 0, NULL);
  long values[] = {3, 1, 2, 1};
  for (int i = 0; i < 4; i++)
    CFArrayAppendValue(array, (const void *)values[i]);
  // Only the last three are sorted.
  CFArraySortValues(array, CFRangeMake(1, 3), compare_ints, NULL);
  long expected[] = {3, 1, 1, 2};
  int res = 0;
  for (int i = 0; i < 4; i++)
    if ((long)CFArrayGetValueAtIndex(array, i) != expected[i])
      res = -1;
  CFMutableArrayRef copy = CFArrayCreateMutableCopy(NULL, 0, array);
  if (res == 0 && (CFArrayGetCount(copy) != 4 ||
                   (long)CFArrayGetValueAtIndex(copy, 3) != 2))
    res = -2;
  CFRelease(copy);
  CFRelease(array);
  return res;
}

int test_NSAssertionHandler() {
  // A failure would end the test app, so only the handler itself is checked.
  NSAssertionHandler *handler = [NSAssertionHandler currentHandler];
  if (handler == nil || [NSAssertionHandler currentHandler] != handler)
    return -1;
  return 0;
}

int test_NSError() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSString *domain = [NSString stringWithUTF8String:"TestDomain"];
  NSDictionary *info = [NSDictionary
      dictionaryWithObjects:[NSArray arrayWithObjects:domain, nil]
                    forKeys:[NSArray arrayWithObjects:domain, nil]];
  NSError *error = [NSError errorWithDomain:domain code:42 userInfo:info];
  int res = 0;
  if (![[error domain] isEqualToString:domain] || [error code] != 42 ||
      ![[error userInfo] isEqual:info])
    res = -1;
  [pool drain];
  return res;
}

@interface URLConnectionDelegate : NSObject {
@public
  int failures;
  NSInteger code;
}
@end

@implementation URLConnectionDelegate
- (void)connection:(NSURLConnection *)connection
    didFailWithError:(NSError *)error {
  failures++;
  code = [error code];
}
@end

#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
// A background thread, since the main thread's run loop needs a window.
void *url_connection_pthread(void *arg) {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  int *res = arg;
  NSURLRequest *request = [NSURLRequest
      requestWithURL:[NSURL
                         URLWithString:[NSString stringWithUTF8String:
                                                     "http://example.com/"]]];
  NSMutableURLRequest *copy = [request mutableCopy];
  if (request == nil || [copy class] != [NSMutableURLRequest class] ||
      ![[copy URL] isEqual:[request URL]])
    *res = -1;
  [copy release];

  // Without a network, the delegate hears of the failure from the run loop.
  URLConnectionDelegate *delegate = [URLConnectionDelegate new];
  NSURLConnection *connection =
      [[NSURLConnection alloc] initWithRequest:request delegate:delegate];
  if (*res == 0 && (connection == nil || delegate->failures != 0))
    *res = -2;
  NSRunLoop *runLoop = [NSRunLoop currentRunLoop];
  [runLoop runMode:NSDefaultRunLoopMode
        beforeDate:[NSDate dateWithTimeIntervalSinceNow:1]];
  if (*res == 0 && (delegate->failures != 1 || delegate->code != -1009))
    *res = -3;
  [connection release];

  // A cancelled connection tells its delegate nothing.
  URLConnectionDelegate *delegate2 = [URLConnectionDelegate new];
  connection = [[NSURLConnection alloc] initWithRequest:request
                                               delegate:delegate2];
  [connection cancel];
  [runLoop runMode:NSDefaultRunLoopMode
        beforeDate:[NSDate dateWithTimeIntervalSinceNow:0.1]];
  if (*res == 0 && delegate2->failures != 0)
    *res = -4;
  [connection release];

  [delegate release];
  [delegate2 release];
  [pool release];
  return NULL;
}
#endif

int test_NSURLConnection_offline() {
#ifdef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // On macOS, this would really go to the network.
  return 0;
#else
  int res = 0;
  pthread_t p;
  if (pthread_create(&p, NULL, url_connection_pthread, &res) != 0 ||
      pthread_join(p, NULL) != 0)
    return -10;
  return res;
#endif
}

int test_NSScanner_scanDouble() {
  NSScanner *scanner = [NSScanner
      scannerWithString:[NSString stringWithUTF8String:"  -1.5e2x .25 7. e3"]];
  double d = 0;
  float f = 0;
  if (![scanner scanDouble:&d] || d != -150.0 || [scanner scanLocation] != 8)
    return -1;
  // "x" isn't a number, and the scanner doesn't move.
  if ([scanner scanDouble:&d] || [scanner scanLocation] != 8)
    return -2;
  scanner = [NSScanner
      scannerWithString:[NSString stringWithUTF8String:" .25 7. e3"]];
  if (![scanner scanFloat:&f] || f != 0.25f)
    return -3;
  if (![scanner scanDouble:&d] || d != 7.0 || [scanner scanLocation] != 7)
    return -4;
  // An exponent needs digits before it.
  if ([scanner scanDouble:&d])
    return -5;
  return 0;
}

int test_NSNumber_objCType() {
  // The type a number is stored as, not always the type it was made with.
  struct {
    NSNumber *number;
    const char *type;
  } cases[] = {
      {[NSNumber numberWithBool:YES], "c"},
      {[NSNumber numberWithShort:-2], "s"},
      {[NSNumber numberWithInt:3], "i"},
      {[NSNumber numberWithUnsignedInt:4], "q"},
      {[NSNumber numberWithLongLong:5], "q"},
      {[NSNumber numberWithFloat:1.5], "f"},
      {[NSNumber numberWithDouble:2.5], "d"},
  };
  for (int i = 0; i < (int)(sizeof(cases) / sizeof(cases[0])); i++) {
    if (strcmp([cases[i].number objCType], cases[i].type) != 0)
      return -1 - i;
  }
  return 0;
}

#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
@interface MoveTestView : UIView {
@public
  int moves, adds, removes;
}
@end
@implementation MoveTestView
- (void)didMoveToSuperview {
  moves++;
}
- (void)didAddSubview:(UIView *)subview {
  adds++;
}
- (void)willRemoveSubview:(UIView *)subview {
  removes++;
}
@end
#endif

#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
// A game keeps a scheduled timer without retaining it, then invalidates it
// twice. The run loop lets go of it later, so the second call is safe.
int test_NSTimer_invalidate_twice() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSObject *target = [[NSObject new] autorelease];
  // Made in an earlier pool, so only the run loop holds it.
  NSAutoreleasePool *inner = [NSAutoreleasePool new];
  NSTimer *timer =
      [NSTimer scheduledTimerWithTimeInterval:60
                                       target:target
                                     selector:@selector(description)
                                     userInfo:nil
                                      repeats:YES];
  [inner drain];
  [timer invalidate];
  [timer invalidate];
  int res = [timer isValid] ? -1 : 0;
  [pool drain];
  return res;
}
#endif

int test_NSURLRequest_HTTPShouldHandleCookies() {
  NSURL *url =
      [NSURL URLWithString:[NSString stringWithUTF8String:"http://a.b/"]];
  NSMutableURLRequest *req = [[NSURLRequest requestWithURL:url] mutableCopy];
  if (![req HTTPShouldHandleCookies]) {
    return -1;
  }
  [req setHTTPShouldHandleCookies:NO];
  BOOL copied = [[[req mutableCopy] autorelease] HTTPShouldHandleCookies];
  BOOL kept = [req HTTPShouldHandleCookies];
  [req release];
  return (kept || copied) ? -2 : 0;
}

int test_NSDate_timeIntervalSinceDate() {
  NSDate *a = [NSDate dateWithTimeIntervalSinceReferenceDate:100.5];
  NSDate *b = [NSDate dateWithTimeIntervalSinceReferenceDate:40];
  if ([a timeIntervalSinceDate:b] != 60.5)
    return -1;
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // nil counts as the reference date, as on iPhone OS (not macOS now).
  if ([a timeIntervalSinceDate:nil] != 100.5)
    return -2;
#endif
  return 0;
}

int test_NSDate_before_1970() {
  NSDate *date = [NSDate dateWithTimeIntervalSince1970:-86400.5];
  return [date timeIntervalSince1970] == -86400.5 ? 0 : -1;
}

#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
@interface PickerTestSource : NSObject
@end
@implementation PickerTestSource
- (NSInteger)numberOfComponentsInPickerView:(UIPickerView *)picker {
  return 2;
}
- (NSInteger)pickerView:(UIPickerView *)picker
    numberOfRowsInComponent:(NSInteger)component {
  return component == 0 ? 5 : 3;
}
@end

int test_UIPickerView_rows() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  PickerTestSource *source = [[PickerTestSource new] autorelease];
  UIPickerView *picker =
      [[[UIPickerView alloc] initWithFrame:CGRectMake(0, 0, 0, 0)] autorelease];
  int res = 0;
  // iPhone OS's size when none is given.
  if ([picker frame].size.width != 320 || [picker frame].size.height != 216)
    res = -1;
  [picker setDataSource:source];
  if (!res && ([picker numberOfComponents] != 2 ||
               [picker numberOfRowsInComponent:0] != 5 ||
               [picker numberOfRowsInComponent:1] != 3 ||
               [picker selectedRowInComponent:0] != 0))
    res = -2;
  [picker selectRow:3 inComponent:0 animated:NO];
  [picker selectRow:2 inComponent:1 animated:YES];
  if (!res && ([picker selectedRowInComponent:0] != 3 ||
               [picker selectedRowInComponent:1] != 2))
    res = -3;
  [picker reloadAllComponents];
  if (!res && [picker selectedRowInComponent:0] != 3)
    res = -4;
  [pool release];
  return res;
}

int test_UIDatePicker() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  UIDatePicker *picker =
      [[[UIDatePicker alloc] initWithFrame:CGRectMake(0, 0, 0, 0)] autorelease];
  int res = 0;
  // Date and time is the default mode.
  if ([picker datePickerMode] != 2 || [picker frame].size.height != 216)
    res = -1;
  [picker setTimeZone:[NSTimeZone timeZoneForSecondsFromGMT:0]];
  [picker setDatePickerMode:1];
  NSDate *min = [NSDate dateWithTimeIntervalSince1970:1000000000];
  NSDate *max = [NSDate dateWithTimeIntervalSince1970:2000000000];
  [picker setMinimumDate:min];
  [picker setMaximumDate:max];
  [picker setDate:[NSDate dateWithTimeIntervalSince1970:1246712709]];
  if (!res && ([[picker date] timeIntervalSince1970] != 1246712709 ||
               [[picker minimumDate] timeIntervalSince1970] != 1000000000 ||
               [[picker maximumDate] timeIntervalSince1970] != 2000000000))
    res = -2;
  // Past a 32-bit time_t.
  [picker setMaximumDate:[NSDate dateWithTimeIntervalSince1970:5000000000]];
  [picker setDate:[NSDate dateWithTimeIntervalSince1970:4102444800]];
  if (!res && [[picker date] timeIntervalSince1970] != 4102444800)
    res = -6;
  // Only divisors of 60 are taken.
  [picker setMinuteInterval:7];
  if (!res && [picker minuteInterval] != 1)
    res = -3;
  [picker setMinuteInterval:15];
  if (!res && [picker minuteInterval] != 15)
    res = -4;
  [picker setDatePickerMode:3];
  [picker setCountDownDuration:5400];
  if (!res && [picker countDownDuration] != 5400)
    res = -5;
  [pool release];
  return res;
}

// Views are told when they move, once per move, and so is the superview.
int test_UIView_move_notifications() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  MoveTestView *a = [[MoveTestView new] autorelease];
  MoveTestView *b = [[MoveTestView new] autorelease];
  MoveTestView *child = [[MoveTestView new] autorelease];
  [a addSubview:child];
  [b addSubview:child];
  [child removeFromSuperview];
  int res = 0;
  if (child->moves != 3)
    res = -1;
  else if (a->adds != 1 || a->removes != 1)
    res = -2;
  else if (b->adds != 1 || b->removes != 1)
    res = -3;
  [pool drain];
  return res;
}

@interface LayoutLayer : CALayer {
@public
  int layouts;
}
@end
@implementation LayoutLayer
- (void)layoutSublayers {
  layouts++;
}
@end

// A new size, or setNeedsLayout, lays the layer out once when asked.
int test_CALayer_layoutSublayers() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  LayoutLayer *layer = [[LayoutLayer new] autorelease];
  [layer setBounds:CGRectMake(0, 0, 10, 10)];
  [layer layoutIfNeeded];
  [layer layoutIfNeeded];
  int res = 0;
  if (layer->layouts != 1)
    res = -1;
  [layer setBounds:CGRectMake(5, 5, 10, 10)];
  [layer layoutIfNeeded];
  if (res == 0 && layer->layouts != 1)
    res = -2;
  [layer setNeedsLayout];
  [layer layoutIfNeeded];
  if (res == 0 && layer->layouts != 2)
    res = -3;
  [pool drain];
  return res;
}

@interface DrawingLayer : CALayer
@end
@implementation DrawingLayer
- (void)drawInContext:(CGContextRef)ctx {
  CGContextSetRGBFillColor(ctx, 0, 0, 1, 1);
  CGContextFillRect(ctx, CGRectMake(0, 0, 2, 2));
}
@end

// A layer subclass's drawInContext: draws it, without a delegate.
int test_CALayer_drawInContext() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  CALayer *layer = [[DrawingLayer new] autorelease];
  [layer setBounds:CGRectMake(0, 0, 2, 2)];
  [layer setNeedsDisplay];
  [layer displayIfNeeded];
  uint8_t pixels[2 * 2 * 4] = {0};
  CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
  CGContextRef c = CGBitmapContextCreate(pixels, 2, 2, 8, 2 * 4, rgb,
                                         kCGImageAlphaPremultipliedLast);
  [layer renderInContext:c];
  int res = 0;
  for (int i = 0; i < 4; i++) {
    if (pixels[i * 4 + 2] != 255 || pixels[i * 4 + 3] != 255)
      res = -1 - i;
  }
  CGContextRelease(c);
  CGColorSpaceRelease(rgb);
  [pool drain];
  return res;
}

@interface CountingLayer : CALayer {
@public
  int draws;
  CGRect clip;
}
@end
@implementation CountingLayer
- (void)drawInContext:(CGContextRef)ctx {
  draws++;
  clip = CGContextGetClipBoundingBox(ctx);
}
@end

// Marking part of a layer redraws it once, then only that part.
// A text field's left view sits at its left edge, shown by its mode.
int test_UITextField_leftView() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  UITextField *field = [[[UITextField alloc]
      initWithFrame:CGRectMake(0, 0, 100, 30)] autorelease];
  UIView *left =
      [[[UIView alloc] initWithFrame:CGRectMake(50, 50, 20, 10)] autorelease];
  [field setLeftView:left];
  [field layoutIfNeeded];
  int res = 0;
  if ([left superview] != field || ![left isHidden])
    res = -1;                // UITextFieldViewModeNever is the default
  [field setLeftViewMode:3]; // UITextFieldViewModeAlways
  [field layoutIfNeeded];
  if (res == 0 && ([left isHidden] ||
                   !CGRectEqualToRect([left frame], CGRectMake(0, 10, 20, 10))))
    res = -2;
  [pool drain];
  return res;
}

// iOS 4's way to make a display link.
int test_UIScreen_displayLink() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSObject *target = [[NSObject new] autorelease];
  id link =
      [[UIScreen mainScreen] displayLinkWithTarget:target
                                          selector:@selector(description)];
  Class cls =
      NSClassFromString([NSString stringWithUTF8String:"CADisplayLink"]);
  int res = (link != nil && [link isKindOfClass:cls]) ? 0 : -1;
  [link invalidate];
  [pool drain];
  return res;
}

// No other device is ever found, so nothing can be sent.
int test_GKSession() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSString *me = [NSString stringWithUTF8String:"Me"];
  Class cls = NSClassFromString([NSString stringWithUTF8String:"GKSession"]);
  GKSession *session = [[[cls alloc] initWithSessionID:nil
                                           displayName:me
                                           sessionMode:2] autorelease];
  int res = 0;
  if ([session peerID] == nil || [session isAvailable])
    res = -1;
  else if (![[session displayNameForPeer:[session peerID]] isEqual:me])
    res = -2;
  else if ([[session peersWithConnectionState:2] count] != 0)
    res = -3;
  NSError *error = nil;
  NSData *data = [NSData dataWithBytes:"x" length:1];
  if (res == 0 && ([session sendDataToAllPeers:data
                                  withDataMode:0
                                         error:&error] ||
                   [error code] != 30508))
    res = -4;
  [pool drain];
  return res;
}

// A layer's border is 0 wide and opaque black until set.
int test_CALayer_border() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  CALayer *layer = [[CALayer new] autorelease];
  const CGFloat *c = CGColorGetComponents([layer borderColor]);
  int res = 0;
  if ([layer borderWidth] != 0 || c[0] != 0 || c[1] != 0 || c[2] != 0 ||
      c[3] != 1)
    res = -1;
  CGColorRef red = CGColorCreateGenericRGB(1, 0, 0, 0.5);
  [layer setBorderColor:red];
  [layer setBorderWidth:2];
  CGColorRelease(red);
  c = CGColorGetComponents([layer borderColor]);
  if (res == 0 &&
      ([layer borderWidth] != 2 || c[0] != 1 || c[1] != 0 || c[3] != 0.5))
    res = -2;
  [pool drain];
  return res;
}

// With no animations, the presentation layer is a copy of the layer.
int test_CALayer_presentationLayer() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  CALayer *layer = [[CAGradientLayer new] autorelease];
  CALayer *sublayer = [[CALayer new] autorelease];
  [layer addSublayer:sublayer];
  [layer setPosition:CGPointMake(10, 20)];
  [layer setOpacity:0.5];
  CALayer *copy = [layer presentationLayer];
  int res = 0;
  if (copy == layer || ![copy isKindOfClass:[CAGradientLayer class]])
    res = -1;
  else if ([copy position].x != 10 || [copy position].y != 20 ||
           [copy opacity] != 0.5)
    res = -2;
  else if ([[copy sublayers] count] != 0 ||
           [[sublayer presentationLayer] superlayer] != nil)
    res = -3;
  [pool drain];
  return res;
}

// A view's content scale factor is its layer's contents scale.
int test_CALayer_contentsScale() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  UIView *view = [[UIView new] autorelease];
  int res = 0;
  if ([view contentScaleFactor] != 1 || [[view layer] contentsScale] != 1)
    res = -1;
  [view setContentScaleFactor:2];
  if (res == 0 && [[view layer] contentsScale] != 2)
    res = -2;
  [[view layer] setContentsScale:3];
  if (res == 0 && [view contentScaleFactor] != 3)
    res = -3;
  [pool drain];
  return res;
}

int test_CALayer_sublayerTransform() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  CALayer *layer = [[CALayer new] autorelease];
  CALayer *sublayer = [[CALayer new] autorelease];
  [layer setBounds:CGRectMake(0, 0, 100, 100)];
  [sublayer setFrame:CGRectMake(0, 0, 10, 10)];
  [layer addSublayer:sublayer];
  int res = CATransform3DIsIdentity([layer sublayerTransform]) ? 0 : -1;
  CATransform3D t = CATransform3DMakeScale(2, 2, 1);
  t.m34 = -1.0 / 500;
  [layer setSublayerTransform:t];
  if (res == 0 && [layer sublayerTransform].m34 != t.m34)
    res = -2;
  // About the anchor point, the centre.
  CGPoint p = [layer convertPoint:CGPointMake(0, 0) fromLayer:sublayer];
  if (res == 0 && (p.x != -50 || p.y != -50))
    res = -3;
  p = [sublayer convertPoint:CGPointMake(50, 50) fromLayer:layer];
  if (res == 0 && (p.x != 50 || p.y != 50))
    res = -4;
  [pool drain];
  return res;
}

@interface DynamicLayer : CALayer
@property(retain) NSString *label;
@property(copy) NSString *copied;
@end
@implementation DynamicLayer
@dynamic label, copied;
@end

int test_CALayer_dynamic_properties() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  DynamicLayer *layer = [[DynamicLayer new] autorelease];
  int res = [layer copied] == nil ? 0 : -1;
  if (res == 0 && ![layer respondsToSelector:@selector(setLabel:)])
    res = -2;
  NSString *a = [NSString stringWithUTF8String:"a"];
  NSString *key = [NSString stringWithUTF8String:"position"];
  NSMutableString *s = [NSMutableString stringWithCapacity:2];
  [s appendString:a];
  [layer setLabel:s];
  [layer setCopied:s];
  [s appendString:a];
  if (res == 0 && [layer label] != s)
    res = -3;
  if (res == 0 && ![[layer copied] isEqualToString:a])
    res = -4;
  NSMutableDictionary *actions = [[NSMutableDictionary new] autorelease];
  [actions setObject:[NSNull null] forKey:key];
  [layer setActions:actions];
  [actions removeAllObjects];
  if (res == 0 && [[layer actions] objectForKey:key] != [NSNull null])
    res = -5;
  [pool drain];
  return res;
}

int test_CALayer_setNeedsDisplayInRect() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  CountingLayer *layer = [[CountingLayer new] autorelease];
  [layer setBounds:CGRectMake(0, 0, 4, 4)];
  [layer setNeedsDisplayInRect:CGRectMake(1, 1, 2, 2)];
  [layer displayIfNeeded];
  [layer displayIfNeeded];
  int res = layer->draws == 1 ? 0 : -1;
  // The first drawing is whole, as there was nothing to keep.
  if (!CGRectEqualToRect(layer->clip, CGRectMake(0, 0, 4, 4))) {
    res = -2;
  }
  [layer setNeedsDisplayInRect:CGRectMake(1, 1, 1, 1)];
  [layer setNeedsDisplayInRect:CGRectMake(2, 2, 1, 1)];
  [layer displayIfNeeded];
  if (!CGRectEqualToRect(layer->clip, CGRectMake(1, 1, 2, 2))) {
    res = -3;
  }
  [pool drain];
  return res;
}

// A layer's background is drawn, then its sublayers where they are.
int test_CALayer_renderInContext() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  CALayer *root = [[CALayer new] autorelease];
  CALayer *sub = [[CALayer new] autorelease];
  [root setBounds:CGRectMake(0, 0, 4, 4)];
  [sub setBounds:CGRectMake(0, 0, 2, 4)];
  [sub setPosition:CGPointMake(3, 2)];
  CGColorRef red = CGColorCreateGenericRGB(1, 0, 0, 1);
  CGColorRef green = CGColorCreateGenericRGB(0, 1, 0, 1);
  [root setBackgroundColor:red];
  [sub setBackgroundColor:green];
  [root addSublayer:sub];
  uint8_t pixels[4 * 4 * 4] = {0};
  CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
  CGContextRef c = CGBitmapContextCreate(pixels, 4, 4, 8, 4 * 4, rgb,
                                         kCGImageAlphaPremultipliedLast);
  [root renderInContext:c];
  int res = 0;
  for (int y = 0; y < 4 && res == 0; y++) {
    for (int x = 0; x < 4; x++) {
      uint8_t *p = &pixels[(y * 4 + x) * 4];
      bool want_green = x >= 2;
      if (p[0] != (want_green ? 0 : 255) || p[1] != (want_green ? 255 : 0)) {
        res = -1 - y * 4 - x;
        break;
      }
    }
  }
  CGContextRelease(c);
  CGColorSpaceRelease(rgb);
  CGColorRelease(red);
  CGColorRelease(green);
  [pool drain];
  return res;
}

// Layers' key paths reach into their position, bounds and transform.
int test_CALayer_setValue_forKeyPath() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
#define S(x) [NSString stringWithUTF8String:x]
  CALayer *layer = [[CALayer new] autorelease];
  [layer setValue:[NSNumber numberWithFloat:5] forKeyPath:S("position.x")];
  [layer setValue:[NSNumber numberWithFloat:7]
       forKeyPath:S("bounds.size.width")];
  [layer setValue:[NSNumber numberWithFloat:2] forKeyPath:S("transform.scale")];
  [layer setValue:[NSNumber numberWithFloat:3]
       forKeyPath:S("transform.translation.y")];
#undef S
  CGAffineTransform t = [layer affineTransform];
  int res = 0;
  if ([layer position].x != 5 || [layer position].y != 0)
    res = -1;
  else if ([layer bounds].size.width != 7)
    res = -2;
  else if (t.a != 2 || t.d != 2 || t.b != 0 || t.tx != 0 || t.ty != 3)
    res = -3;
  [pool drain];
  return res;
}
#endif

// Classes we have are found, others give nil, as on iOS.
int test_NSClassFromString() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  int res = 0;
  if (NSClassFromString([NSString stringWithUTF8String:"NSArray"]) !=
      [NSArray class])
    res = -1;
  else if (NSClassFromString([NSString stringWithUTF8String:"NoSuchClass"]))
    res = -2;
  // Also classes nothing has used yet.
  else if (objc_getClass("NSXMLParser") == nil)
    res = -3;
  else if (objc_getClass("NoSuchClass") != nil)
    res = -4;
  else if (objc_lookUpClass("NSXMLParser") != objc_getClass("NSXMLParser") ||
           objc_lookUpClass("NoSuchClass") != nil)
    res = -5;
  [pool drain];
  return res;
}

// Each key but the last is looked up, and the last one set.
int test_setValue_forKeyPath() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
#define S(x) [NSString stringWithUTF8String:x]
  NSMutableDictionary *inner = [NSMutableDictionary dictionary];
  NSMutableDictionary *outer = [NSMutableDictionary dictionary];
  [outer setObject:inner forKey:S("a")];
  [outer setValue:S("x") forKeyPath:S("a.b")];
  [outer setValue:S("y") forKeyPath:S("c")];
  int res = 0;
  if (![[inner objectForKey:S("b")] isEqual:S("x")])
    res = -1;
  else if (![[outer objectForKey:S("c")] isEqual:S("y")])
    res = -2;
#undef S
  [pool drain];
  return res;
}

int test_valueForKey() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  KVCGetterTest *obj = [KVCGetterTest new];
  NSString *count = [NSString stringWithUTF8String:"count"];
  NSString *ratio = [NSString stringWithUTF8String:"ratio"];
  NSString *enabled = [NSString stringWithUTF8String:"enabled"];
  NSString *name = [NSString stringWithUTF8String:"name"];
  int res = 0;

  // An accessor comes before the ivar of the same name.
  if ([[obj valueForKey:count] intValue] != 7)
    res = -1;
  // Then an ivar, wrapped in an NSNumber.
  else if ([[obj valueForKey:ratio] floatValue] != 1.5)
    res = -2;
  // is<Key> accessors.
  else if (![[obj valueForKey:enabled] boolValue])
    res = -3;
  else if ([obj valueForKey:name] != nil)
    res = -4;

  // Missing values are NSNull.
  NSDictionary *dict = [obj
      dictionaryWithValuesForKeys:[NSArray arrayWithObjects:count, name, nil]];
  if (res == 0 &&
      ([dict count] != 2 || [[dict objectForKey:count] intValue] != 7 ||
       [dict objectForKey:name] != [NSNull null]))
    res = -5;

  [obj release];
  [pool drain];
  return res;
}

int test_NSString_ranges_and_encodings() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  int res = 0;
  NSString *s = [NSString stringWithUTF8String:"abcABCabc"];
  NSString *abc = [NSString stringWithUTF8String:"abc"];
  NSRange all = NSMakeRange(0, 9);
  NSRange r;
  // Only matches inside the range count.
  r = [s rangeOfString:abc options:0 range:NSMakeRange(1, 8)];
  if (r.location != 6 || r.length != 3)
    res = -1;
  r = [s rangeOfString:abc
               options:NSCaseInsensitiveSearch
                 range:NSMakeRange(1, 8)];
  if (res == 0 && r.location != 3)
    res = -2;
  r = [s rangeOfString:abc
               options:NSBackwardsSearch | NSCaseInsensitiveSearch
                 range:NSMakeRange(0, 8)];
  if (res == 0 && r.location != 3)
    res = -3;
  r = [s rangeOfString:abc options:NSAnchoredSearch range:NSMakeRange(1, 8)];
  if (res == 0 && r.location != NSNotFound)
    res = -4;
  r = [s rangeOfString:abc
               options:NSAnchoredSearch | NSBackwardsSearch
                 range:all];
  if (res == 0 && r.location != 6)
    res = -5;

  // "héllo": é is two bytes in UTF-8, one in Latin-1, none in ASCII.
  NSString *h = [NSString stringWithUTF8String:"h\xc3\xa9llo"];
  if (res == 0 && ([h canBeConvertedToEncoding:1 /* ASCII */] ||
                   ![h canBeConvertedToEncoding:5 /* ISO Latin 1 */] ||
                   ![h canBeConvertedToEncoding:4 /* UTF-8 */]))
    res = -6;
  char buf[8] = {0};
  NSUInteger used = 0;
  NSRange left;
  // Only whole characters fit.
  BOOL ok = [h getBytes:buf
              maxLength:2
             usedLength:&used
               encoding:4
                options:0
                  range:NSMakeRange(0, 5)
         remainingRange:&left];
  if (res == 0 && (!ok || used != 1 || buf[0] != 'h' || left.location != 1 ||
                   left.length != 4))
    res = -7;
  // It stops at a character the encoding can't hold.
  ok = [h getBytes:buf
           maxLength:8
          usedLength:&used
            encoding:1
             options:0
               range:NSMakeRange(0, 5)
      remainingRange:&left];
  if (res == 0 && (!ok || used != 1 || left.location != 1))
    res = -8;
  // Without a buffer, it measures.
  ok = [h getBytes:NULL
           maxLength:0
          usedLength:&used
            encoding:4
             options:0
               range:NSMakeRange(0, 5)
      remainingRange:NULL];
  if (res == 0 && (!ok || used != 6))
    res = -9;

  NSMutableString *m = [NSMutableString stringWithCapacity:16];
  [m appendString:[NSString stringWithUTF8String:"hello world"]];
  [m replaceCharactersInRange:NSMakeRange(6, 5)
                   withString:[NSString stringWithUTF8String:"there"]];
  if (res == 0 &&
      ![m isEqualToString:[NSString stringWithUTF8String:"hello there"]])
    res = -10;
  [pool drain];
  return res;
}

int test_NSData_description() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  int res = 0;
  NSData *data = [NSData dataWithBytes:"\x01\xabHello" length:7];
  // The iPhone OS format. macOS 10.15 and later use a different one.
#ifdef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  if ([data description] == nil)
    res = -1;
#else
  if (![[data description]
          isEqualToString:[NSString stringWithUTF8String:"<01ab4865 6c6c6f>"]])
    res = -1;
  NSData *empty = [NSData dataWithBytes:"" length:0];
  if (![[empty description]
          isEqualToString:[NSString stringWithUTF8String:"<>"]])
    res = -2;
#endif
  [pool drain];
  return res;
}

int test_CC_SHA256() {
  // SHA-256 of "hello world"
  const unsigned char expected[CC_SHA256_DIGEST_LENGTH] = {
      0xb9, 0x4d, 0x27, 0xb9, 0x93, 0x4d, 0x3e, 0x08, 0xa5, 0x2e, 0x52,
      0xd7, 0xda, 0x7d, 0xab, 0xfa, 0xc4, 0x84, 0xef, 0xe3, 0x7a, 0x53,
      0x80, 0xee, 0x90, 0x88, 0xf7, 0xac, 0xe2, 0xef, 0xcd, 0xe9};
  unsigned char md[CC_SHA256_DIGEST_LENGTH];

  CC_SHA256("hello world", 11, md);
  if (memcmp(md, expected, sizeof(md)) != 0)
    return -1;

  CC_SHA256_CTX ctx, copy;
  CC_SHA256_Init(&ctx);
  CC_SHA256_Update(&ctx, "hello ", 6);
  copy = ctx;
  CC_SHA256_Update(&ctx, "world", 5);
  CC_SHA256_Final(md, &ctx);
  if (memcmp(md, expected, sizeof(md)) != 0)
    return -2;

  // A copied context carries on independently.
  CC_SHA256_Update(&copy, "world", 5);
  CC_SHA256_Final(md, &copy);
  if (memcmp(md, expected, sizeof(md)) != 0)
    return -3;

  // Several blocks, fed in pieces that don't line up with them.
  unsigned char data[200];
  for (int i = 0; i < 200; i++)
    data[i] = i;
  unsigned char oneshot[CC_SHA256_DIGEST_LENGTH];
  CC_SHA256(data, 200, oneshot);
  CC_SHA256_Init(&ctx);
  CC_SHA256_Update(&ctx, data, 1);
  CC_SHA256_Update(&ctx, data + 1, 70);
  CC_SHA256_Update(&ctx, data + 71, 129);
  CC_SHA256_Final(md, &ctx);
  if (memcmp(md, oneshot, sizeof(md)) != 0)
    return -4;

  return 0;
}

int test_CCCrypt() {
  const unsigned char key[32] = {
      0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a,
      0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15,
      0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f};
  unsigned char out[48];
  size_t moved = 0;

  // FIPS-197 AES-128 example, ECB without padding.
  const unsigned char plain[16] = {0x00, 0x11, 0x22, 0x33, 0x44, 0x55,
                                   0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb,
                                   0xcc, 0xdd, 0xee, 0xff};
  const unsigned char ecb128[16] = {0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b,
                                    0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80,
                                    0x70, 0xb4, 0xc5, 0x5a};
  if (CCCrypt(kCCEncrypt, kCCAlgorithmAES128, kCCOptionECBMode, key, 16, NULL,
              plain, 16, out, sizeof(out), &moved) != kCCSuccess ||
      moved != 16 || memcmp(out, ecb128, 16) != 0)
    return -1;
  if (CCCrypt(kCCDecrypt, kCCAlgorithmAES128, kCCOptionECBMode, key, 16, NULL,
              ecb128, 16, out, sizeof(out), &moved) != kCCSuccess ||
      moved != 16 || memcmp(out, plain, 16) != 0)
    return -2;

  // FIPS-197 AES-256 example.
  const unsigned char ecb256[16] = {0x8e, 0xa2, 0xb7, 0xca, 0x51, 0x67,
                                    0x45, 0xbf, 0xea, 0xfc, 0x49, 0x90,
                                    0x4b, 0x49, 0x60, 0x89};
  if (CCCrypt(kCCEncrypt, kCCAlgorithmAES128, kCCOptionECBMode, key, 32, NULL,
              plain, 16, out, sizeof(out), &moved) != kCCSuccess ||
      moved != 16 || memcmp(out, ecb256, 16) != 0)
    return -3;

  // CBC with PKCS7 padding and an IV.
  const unsigned char iv[16] = {0x0f, 0x0e, 0x0d, 0x0c, 0x0b, 0x0a, 0x09, 0x08,
                                0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01, 0x00};
  const unsigned char cbc[16] = {0x3f, 0xb5, 0x1c, 0x0c, 0xcb, 0xcb,
                                 0x53, 0x3b, 0xb8, 0x2a, 0x08, 0xe6,
                                 0x81, 0x70, 0x13, 0xea};
  if (CCCrypt(kCCEncrypt, kCCAlgorithmAES128, kCCOptionPKCS7Padding, key, 16,
              iv, "hello world", 11, out, sizeof(out), &moved) != kCCSuccess ||
      moved != 16 || memcmp(out, cbc, 16) != 0)
    return -4;
  // Decrypted in place.
  if (CCCrypt(kCCDecrypt, kCCAlgorithmAES128, kCCOptionPKCS7Padding, key, 16,
              iv, out, 16, out, sizeof(out), &moved) != kCCSuccess ||
      moved != 11 || memcmp(out, "hello world", 11) != 0)
    return -5;

  // A whole block of input gets a whole block of padding. Without an
  // IV, CBC uses one of all zeroes.
  const unsigned char cbc256[32] = {
      0xd8, 0xc9, 0x57, 0x58, 0xe3, 0x35, 0x3e, 0x53, 0x0f, 0xa5, 0x2b,
      0xd1, 0x0e, 0x73, 0xb9, 0x86, 0x4f, 0x6b, 0xa3, 0x02, 0x22, 0x07,
      0x4c, 0x4d, 0x47, 0x7c, 0x3f, 0x29, 0x4f, 0x12, 0xa8, 0x2f};
  if (CCCrypt(kCCEncrypt, kCCAlgorithmAES128, kCCOptionPKCS7Padding, key, 32,
              NULL, "0123456789abcdef", 16, out, sizeof(out),
              &moved) != kCCSuccess ||
      moved != 32 || memcmp(out, cbc256, 32) != 0)
    return -6;

  // Too small an output buffer says how much is needed.
  moved = 0;
  if (CCCrypt(kCCEncrypt, kCCAlgorithmAES128, kCCOptionPKCS7Padding, key, 16,
              iv, "hello world", 11, out, 15, &moved) != kCCBufferTooSmall ||
      moved != 16)
    return -7;

  // Without padding, the input must be whole blocks.
  if (CCCrypt(kCCEncrypt, kCCAlgorithmAES128, 0, key, 16, iv, "hello world", 11,
              out, sizeof(out), &moved) != kCCAlignmentError)
    return -8;

  // AES has no 20-byte keys.
  if (CCCrypt(kCCEncrypt, kCCAlgorithmAES128, 0, key, 20, iv, plain, 16, out,
              sizeof(out), &moved) == kCCSuccess)
    return -9;

  return 0;
}

int test_CCHmac() {
  const char *key = "key";
  const char *data = "The quick brown fox jumps over the lazy dog";
  unsigned char mac[64];

  const unsigned char sha1[20] = {0xde, 0x7c, 0x9b, 0x85, 0xb8, 0xb7, 0x8a,
                                  0xa6, 0xbc, 0x8a, 0x7a, 0x36, 0xf7, 0x0a,
                                  0x90, 0x70, 0x1c, 0x9d, 0xb4, 0xd9};
  CCHmac(kCCHmacAlgSHA1, key, 3, data, strlen(data), mac);
  if (memcmp(mac, sha1, sizeof(sha1)) != 0)
    return -1;

  const unsigned char md5[16] = {0x80, 0x07, 0x07, 0x13, 0x46, 0x3e,
                                 0x77, 0x49, 0xb9, 0x0c, 0x2d, 0xc2,
                                 0x49, 0x11, 0xe2, 0x75};
  CCHmac(kCCHmacAlgMD5, key, 3, data, strlen(data), mac);
  if (memcmp(mac, md5, sizeof(md5)) != 0)
    return -2;

  const unsigned char sha256[32] = {
      0xf7, 0xbc, 0x83, 0xf4, 0x30, 0x53, 0x84, 0x24, 0xb1, 0x32, 0x98,
      0xe6, 0xaa, 0x6f, 0xb1, 0x43, 0xef, 0x4d, 0x59, 0xa1, 0x49, 0x46,
      0x17, 0x59, 0x97, 0x47, 0x9d, 0xbc, 0x2d, 0x1a, 0x3c, 0xd8};
  CCHmac(kCCHmacAlgSHA256, key, 3, data, strlen(data), mac);
  if (memcmp(mac, sha256, sizeof(sha256)) != 0)
    return -3;

  const unsigned char sha512[64] = {
      0xb4, 0x2a, 0xf0, 0x90, 0x57, 0xba, 0xc1, 0xe2, 0xd4, 0x17, 0x08,
      0xe4, 0x8a, 0x90, 0x2e, 0x09, 0xb5, 0xff, 0x7f, 0x12, 0xab, 0x42,
      0x8a, 0x4f, 0xe8, 0x66, 0x53, 0xc7, 0x3d, 0xd2, 0x48, 0xfb, 0x82,
      0xf9, 0x48, 0xa5, 0x49, 0xf7, 0xb7, 0x91, 0xa5, 0xb4, 0x19, 0x15,
      0xee, 0x4d, 0x1e, 0xc3, 0x93, 0x53, 0x57, 0xe4, 0xe2, 0x31, 0x72,
      0x50, 0xd0, 0x37, 0x2a, 0xfa, 0x2e, 0xbe, 0xeb, 0x3a};
  CCHmac(kCCHmacAlgSHA512, key, 3, data, strlen(data), mac);
  if (memcmp(mac, sha512, sizeof(sha512)) != 0)
    return -4;

  return 0;
}

int test_sscanf() {
  int a, b;
  short c, d;
  float f;
  double lf;
  char str[256], str1[16];
  int matched = sscanf("1.23", "%d.%d", &a, &b);
  if (!(matched == 2 && a == 1 && b == 23))
    return -1;
  matched = sscanf("abc111.42", "abc%d.%d", &a, &b);
  if (!(matched == 2 && a == 111 && b == 42))
    return -2;
  matched = sscanf("abc", "%d.%d", &a, &b);
  if (matched != 0)
    return -3;
  matched = sscanf("abc,8", "%[^,],%d", str, &b);
  if (!(matched == 2 && strcmp(str, "abc") == 0 && b == 8))
    return -4;
  matched = sscanf("9,10", "%hi,%i", &c, &a);
  if (!(matched == 2 && c == 9 && a == 10))
    return -5;
  matched = sscanf("DUMMY", "%d", &a);
  if (matched != 0)
    return -6;
  matched = sscanf("+10 -10", "%d %d", &a, &b);
  if (!(matched == 2 && a == 10 && b == -10))
    return -7;
  matched = sscanf("+10 -10", "%hd %hd", &c, &d);
  if (!(matched == 2 && c == 10 && d == -10))
    return -9;
  matched = sscanf("3000\\t4", "%d %d", &a, &b);
  if (!(matched == 1 && a == 3000))
    return -10;
  matched = sscanf("0xFF0000", "%08x", &a);
  if (!(matched == 1 && a == 16711680))
    return -11;
  matched = sscanf("ABC\t1\t", "%s %f", str, &f);
  if (!(matched == 2 && strcmp(str, "ABC") == 0 && f == 1.0))
    return -12;
  matched = sscanf("ABC   1\t", "%s\t%f", str, &f);
  if (!(matched == 2 && strcmp(str, "ABC") == 0 && f == 1.0))
    return -13;
  matched = sscanf("MAX\t\t\t48.0\r\n", "%s %f", str, &f);
  if (!(matched == 2 && strcmp(str, "MAX") == 0 && f == 48.0))
    return -14;
  matched = sscanf("011", "%i", &a);
  if (!(matched == 1 && a == 9))
    return -15;
  matched = sscanf("09", "%i", &a);
  if (!(matched == 1 && a == 0))
    return -16;
  matched = sscanf("FF00", "%2x%2x", &a, &b);
  if (!(matched == 2 && a == 255 && b == 0))
    return -17;
  matched = sscanf("aa", "%10x", &a);
  if (!(matched == 1 && a == 170))
    return -18;
  matched = sscanf("3.14159265359", "%lf", &lf);
  if (!(matched == 1 && lf == 3.14159265359))
    return -19;
  matched = sscanf("hello123", "%[a-z]", str);
  if (!(matched == 1 && strcmp(str, "hello") == 0))
    return -20;
  matched = sscanf("abc123", "%[^0-9]", str);
  if (!(matched == 1 && strcmp(str, "abc") == 0))
    return -21;
  matched = sscanf("-123", "%[-0-9]", str);
  if (!(matched == 1 && strcmp(str, "-123") == 0))
    return -22;
  matched = sscanf("a-b", "%[a-z-]", str);
  if (!(matched == 1 && strcmp(str, "a-b") == 0))
    return -23;
  matched = sscanf("123", "%[^0-9]", str);
  if (matched != 0)
    return -24;
  matched = sscanf("Var_123 =", "%[A-Za-z0-9_]", str);
  if (!(matched == 1 && strcmp(str, "Var_123") == 0))
    return -25;
  matched = sscanf("NAME", "%s", str);
  if (!(matched == 1 && strcmp(str, "NAME") == 0))
    return -26;
  matched = sscanf("   NAME", "%s", str);
  if (!(matched == 1 && strcmp(str, "NAME") == 0))
    return -27;
  matched = sscanf("A B", "%s %s", str, str1);
  if (!(matched == 2 && strcmp(str, "A") == 0 && strcmp(str1, "B") == 0))
    return -28;
  matched = sscanf("numJoints 110\n", " numJoints %d", &a);
  if (!(matched == 1 && a == 110))
    return -29;
  float f1, f2, f3, f4, f5, f6;
  matched = sscanf(
      "	\"origin\"	-1 ( 0 0 0 ) ( -0.7071067095 0 0 )		// ",
      "%s %d ( %f %f %f ) ( %f %f %f )", str, &a, &f1, &f2, &f3, &f4, &f5, &f6);
  if (!(matched == 8 && strcmp(str, "\"origin\"") == 0 && a == -1 && f1 == 0 &&
        fabs(f4 + 0.7071067095) < 1e-10 && f6 == 0))
    return -30;
  // '%g' test cases
  matched = sscanf("123", "%g", &f);
  if (!(matched == 1 && f == 123.0f))
    return -31;
  matched = sscanf("1.23", "%g", &f);
  if (!(matched == 1 && fabs(f - 1.23f) < 1e-5f))
    return -32;
  matched = sscanf("1.23e-4", "%g", &f);
  if (!(matched == 1 && fabs(f - 1.23e-4f) < 1e-8f))
    return -33;
  matched = sscanf("1.23E4", "%g", &f);
  if (!(matched == 1 && fabs(f - 12300.0f) < 1e-5f))
    return -34;
  matched = sscanf("+1.23", "%g", &f);
  if (!(matched == 1 && fabs(f - 1.23f) < 1e-5f))
    return -35;
  matched = sscanf("-1.23", "%g", &f);
  if (!(matched == 1 && fabs(f - -1.23f) < 1e-5f))
    return -36;
  matched = sscanf(".5", "%g", &f);
  if (!(matched == 1 && fabs(f - 0.5f) < 1e-5f))
    return -37;
  matched = sscanf("-.5", "%g", &f);
  if (!(matched == 1 && fabs(f - -0.5f) < 1e-5f))
    return -38;
  matched = sscanf("1e5", "%g", &f);
  if (!(matched == 1 && fabs(f - 100000.0f) < 1e-5f))
    return -39;
  matched = sscanf("1.e5", "%g", &f);
  if (!(matched == 1 && fabs(f - 100000.0f) < 1e-5f))
    return -40;
  matched = sscanf("  1.23", "%g", &f);
  if (!(matched == 1 && fabs(f - 1.23f) < 1e-5f))
    return -41;
  matched = sscanf("+1.23e+4", "%g", &f);
  if (!(matched == 1 && fabs(f - 12300.0f) < 1e-5f))
    return -42;
  matched = sscanf("-1.23e-4", "%g", &f);
  if (!(matched == 1 && fabs(f - -0.000123f) < 1e-8f))
    return -43;
  matched = sscanf("123.", "%g", &f);
  if (!(matched == 1 && f == 123.0f))
    return -44;
  // max_width for %[ specifier
  matched = sscanf("hello", "%3[a-z]", str);
  if (!(matched == 1 && strcmp(str, "hel") == 0))
    return -45;
  matched = sscanf("abcXYZ", "%3[a-z]%3[A-Z]", str, str1);
  if (!(matched == 2 && strcmp(str, "abc") == 0 && strcmp(str1, "XYZ") == 0))
    return -46;
  matched = sscanf("abc,def", "%3[^,],%3[^,]", str, str1);
  if (!(matched == 2 && strcmp(str, "abc") == 0 && strcmp(str1, "def") == 0))
    return -47;
  matched = sscanf("abcdef", "%3[a-z]", str);
  if (!(matched == 1 && strcmp(str, "abc") == 0))
    return -48;
  matched = sscanf("ab", "%5[a-z]", str);
  if (!(matched == 1 && strcmp(str, "ab") == 0))
    return -49;
  // width of 1
  matched = sscanf("abc", "%1[a-z]", str);
  if (!(matched == 1 && strcmp(str, "a") == 0))
    return -50;
  // negated set stopped by width, not by excluded char
  matched = sscanf("abcde", "%3[^X]", str);
  if (!(matched == 1 && strcmp(str, "abc") == 0))
    return -51;
  // negated set stopped by excluded char before width is reached
  matched = sscanf("abXde", "%5[^X]", str);
  if (!(matched == 1 && strcmp(str, "ab") == 0))
    return -52;
  // input length exactly equals width
  matched = sscanf("abc", "%3[a-z]", str);
  if (!(matched == 1 && strcmp(str, "abc") == 0))
    return -53;
  // width limits %[ leaving remainder for next conversion
  matched = sscanf("abcdef", "%3[a-z]%s", str, str1);
  if (!(matched == 2 && strcmp(str, "abc") == 0 && strcmp(str1, "def") == 0))
    return -54;
  // first char not in set with width: no match
  matched = sscanf("123", "%3[a-z]", str);
  if (matched != 0)
    return -55;
  // %hu (unsigned short) edge cases
  unsigned short us, us2;
  matched = sscanf("0", "%hu", &us);
  if (!(matched == 1 && us == 0))
    return -56;
  matched = sscanf("65535", "%hu", &us);
  if (!(matched == 1 && us == 65535))
    return -57;
  // Truncation: 65536 wraps to 0 as unsigned short
  matched = sscanf("65536", "%hu", &us);
  if (!(matched == 1 && us == 0))
    return -58;
  // Truncation: 65537 wraps to 1 as unsigned short
  matched = sscanf("65537", "%hu", &us);
  if (!(matched == 1 && us == 1))
    return -59;
  matched = sscanf("100 200", "%hu %hu", &us, &us2);
  if (!(matched == 2 && us == 100 && us2 == 200))
    return -60;
  // width limits the conversion
  matched = sscanf("12345", "%3hu", &us);
  if (!(matched == 1 && us == 123))
    return -61;
  // %hhu (unsigned char) edge cases
  unsigned char uc, uc2;
  matched = sscanf("0", "%hhu", &uc);
  if (!(matched == 1 && uc == 0))
    return -62;
  matched = sscanf("255", "%hhu", &uc);
  if (!(matched == 1 && uc == 255))
    return -63;
  // Truncation: 256 wraps to 0 as unsigned char
  matched = sscanf("256", "%hhu", &uc);
  if (!(matched == 1 && uc == 0))
    return -64;
  // Truncation: 257 wraps to 1 as unsigned char
  matched = sscanf("257", "%hhu", &uc);
  if (!(matched == 1 && uc == 1))
    return -65;
  matched = sscanf("10 20", "%hhu %hhu", &uc, &uc2);
  if (!(matched == 2 && uc == 10 && uc2 == 20))
    return -66;
  // width limits the conversion
  matched = sscanf("12345", "%2hhu", &uc);
  if (!(matched == 1 && uc == 12))
    return -67;
  // Overflow above UINT_MAX: per C semantics, the input is parsed as
  // a wide unsigned and only the low bits are stored, so 0x100000000
  // gives 0 in both u16 and u8.
  matched = sscanf("4294967296", "%hu", &us);
  if (!(matched == 1 && us == 0))
    return -68;
  matched = sscanf("4294967296", "%hhu", &uc);
  if (!(matched == 1 && uc == 0))
    return -69;
  // %hx (unsigned short, hex) truncation
  matched = sscanf("ffff", "%hx", &us);
  if (!(matched == 1 && us == 0xFFFF))
    return -70;
  // Truncation: 0x10000 wraps to 0 as unsigned short
  matched = sscanf("10000", "%hx", &us);
  if (!(matched == 1 && us == 0))
    return -71;
  // Truncation: 0x10001 wraps to 1 as unsigned short
  matched = sscanf("10001", "%hx", &us);
  if (!(matched == 1 && us == 1))
    return -72;
  // %hhx (unsigned char, hex) truncation
  matched = sscanf("ff", "%hhx", &uc);
  if (!(matched == 1 && uc == 0xFF))
    return -73;
  // Truncation: 0x100 wraps to 0 as unsigned char
  matched = sscanf("100", "%hhx", &uc);
  if (!(matched == 1 && uc == 0))
    return -74;
  // Truncation: 0x101 wraps to 1 as unsigned char
  matched = sscanf("101", "%hhx", &uc);
  if (!(matched == 1 && uc == 1))
    return -75;
  // %hd (signed short) edge cases
  short ss, ss2;
  matched = sscanf("0", "%hd", &ss);
  if (!(matched == 1 && ss == 0))
    return -76;
  matched = sscanf("32767", "%hd", &ss);
  if (!(matched == 1 && ss == 32767))
    return -77;
  matched = sscanf("-32768", "%hd", &ss);
  if (!(matched == 1 && ss == -32768))
    return -78;
  // Truncation: 32768 wraps to -32768 as signed short
  matched = sscanf("32768", "%hd", &ss);
  if (!(matched == 1 && ss == -32768))
    return -79;
  // Truncation: -32769 wraps to 32767 as signed short
  matched = sscanf("-32769", "%hd", &ss);
  if (!(matched == 1 && ss == 32767))
    return -80;
  matched = sscanf("-100 200", "%hd %hd", &ss, &ss2);
  if (!(matched == 2 && ss == -100 && ss2 == 200))
    return -81;
  // width limits the conversion
  matched = sscanf("12345", "%3hd", &ss);
  if (!(matched == 1 && ss == 123))
    return -82;
  // width counts the sign character
  matched = sscanf("-12345", "%4hd", &ss);
  if (!(matched == 1 && ss == -123))
    return -83;
  // %hhd (signed char) edge cases
  signed char sc, sc2;
  matched = sscanf("0", "%hhd", &sc);
  if (!(matched == 1 && sc == 0))
    return -84;
  matched = sscanf("127", "%hhd", &sc);
  if (!(matched == 1 && sc == 127))
    return -85;
  matched = sscanf("-128", "%hhd", &sc);
  if (!(matched == 1 && sc == -128))
    return -86;
  // Truncation: 128 wraps to -128 as signed char
  matched = sscanf("128", "%hhd", &sc);
  if (!(matched == 1 && sc == -128))
    return -87;
  // Truncation: -129 wraps to 127 as signed char
  matched = sscanf("-129", "%hhd", &sc);
  if (!(matched == 1 && sc == 127))
    return -88;
  matched = sscanf("-10 20", "%hhd %hhd", &sc, &sc2);
  if (!(matched == 2 && sc == -10 && sc2 == 20))
    return -89;
  // width limits the conversion
  matched = sscanf("12345", "%2hhd", &sc);
  if (!(matched == 1 && sc == 12))
    return -90;
  // width counts the sign character
  matched = sscanf("-12345", "%3hhd", &sc);
  if (!(matched == 1 && sc == -12))
    return -91;
  // max_width for %s specifier
  // width truncates a longer token
  matched = sscanf("abcdef", "%3s", str);
  if (!(matched == 1 && strcmp(str, "abc") == 0))
    return -92;
  // width larger than the token reads the whole token
  matched = sscanf("ab", "%5s", str);
  if (!(matched == 1 && strcmp(str, "ab") == 0))
    return -93;
  // width of 1
  matched = sscanf("abc", "%1s", str);
  if (!(matched == 1 && strcmp(str, "a") == 0))
    return -94;
  // input length exactly equals width
  matched = sscanf("abc", "%3s", str);
  if (!(matched == 1 && strcmp(str, "abc") == 0))
    return -95;
  // %s stopped by whitespace before width is reached
  matched = sscanf("ab cd", "%5s", str);
  if (!(matched == 1 && strcmp(str, "ab") == 0))
    return -96;
  // leading whitespace is skipped and does not count towards width
  matched = sscanf("   abcdef", "%3s", str);
  if (!(matched == 1 && strcmp(str, "abc") == 0))
    return -97;
  // width limits %s leaving remainder for next conversion
  matched = sscanf("abcdef", "%3s%s", str, str1);
  if (!(matched == 2 && strcmp(str, "abc") == 0 && strcmp(str1, "def") == 0))
    return -98;
  // two width-limited %s split a single token
  matched = sscanf("abcdefgh", "%3s%3s", str, str1);
  if (!(matched == 2 && strcmp(str, "abc") == 0 && strcmp(str1, "def") == 0))
    return -99;
  // width-truncated %s leaves the remainder for a following %d
  matched = sscanf("abc123", "%3s%d", str, &a);
  if (!(matched == 2 && strcmp(str, "abc") == 0 && a == 123))
    return -100;
  // %ld and %lu are 32-bit; %lld and %qd are 64-bit
  long l;
  unsigned long ul;
  long long ll, q;
  matched = sscanf("-7 8 -5000000000 6000000000", "%ld %lu %lld %qd", &l, &ul,
                   &ll, &q);
  if (!(matched == 4 && l == -7 && ul == 8 && ll == -5000000000LL &&
        q == 6000000000LL))
    return -101;
  // %i with a lone 0 or sign at the end of the input
  a = 5;
  matched = sscanf("a\tb\t0", "%[^\t]\t%[^\t]\t%i", str, str1, &a);
  if (!(matched == 3 && strcmp(str, "a") == 0 && strcmp(str1, "b") == 0 &&
        a == 0))
    return -102;
  matched = sscanf("-", "%i", &a);
  if (matched != 0)
    return -103;
  return 0;
}

int test_swscanf() {
  int a, b;
  int matched = swscanf(L"1.23", L"%d.%d", &a, &b);
  if (!(matched == 2 && a == 1 && b == 23))
    return -1;
  matched = swscanf(L"str_01", L"str_%2d", &a);
  if (!(matched == 1 && a == 1))
    return -2;
  return 0;
}

int test_realloc() {
  void *ptr = realloc(NULL, 32);
  memmove(ptr, "abcd", 4);
  ptr = realloc(ptr, 64);
  int res = memcmp(ptr, "abcd", 4);
  free(ptr);
  return res == 0 ? 0 : -1;
}

int test_valloc() {
  void *ptr = valloc(1);
  // Assume at least 4Kb page size alignment
  if (((uintptr_t)ptr & 0xFFF) != 0) {
    return -1;
  }
  if (ptr == NULL)
    return -2;
  ptr = realloc(ptr, 16);
  if (ptr == NULL)
    return -3;
  free(ptr);
  return 0;
}

int test_atof() {
  if (atof("1") != 1)
    return -1;
  if (atof("-1") != -1)
    return -2;
  if (atof("01") != 1)
    return -3;
  if (atof("-01") != -1)
    return -4;
  if (atof("10") != 10)
    return -5;
  if (atof("-10") != -10)
    return -6;
  if (atof("010") != 10)
    return -7;
  if (atof("-010") != -10)
    return -8;
  if (atof("1.0") != 1)
    return -9;
  if (atof("-1.0") != -1)
    return -10;
  if (atof("01.0") != 1)
    return -11;
  if (atof("-01.0") != -1)
    return -12;
  if (atof("10.0") != 10)
    return -13;
  if (atof("-10.0") != -10)
    return -14;
  if (atof("010.0") != 10)
    return -15;
  if (atof("-010.0") != -10)
    return -16;
  if (atof("1.5") != 1.5)
    return -17;
  if (atof("-1.5") != -1.5)
    return -18;
  if (atof("01.5") != 1.5)
    return -19;
  if (atof("-01.5") != -1.5)
    return -20;
  if (atof("10.5") != 10.5)
    return -21;
  if (atof("-10.5") != -10.5)
    return -22;
  if (atof("010.5") != 10.5)
    return -23;
  if (atof("-010.5") != -10.5)
    return -24;
  if (atof("  +123.456e7with text right after") != 1234560000)
    return -25;
  if (atof("Text before a number 123.456") != 0)
    return -26;
  return 0;
}

int test_strtof() {
  char *text = "1";
  char *endptr;
  if (strtof(text, &endptr) != 1.0 || endptr != text + 1)
    return -1;
  text = "-1";
  if (strtof(text, &endptr) != -1.0 || endptr != text + 2)
    return -2;
  text = "01";
  if (strtof(text, &endptr) != 1.0 || endptr != text + 2)
    return -3;
  text = "-01";
  if (strtof(text, &endptr) != -1.0 || endptr != text + 3)
    return -4;
  text = "10";
  if (strtof(text, &endptr) != 10.0 || endptr != text + 2)
    return -5;
  text = "-10";
  if (strtof(text, &endptr) != -10.0 || endptr != text + 3)
    return -6;
  text = "010";
  if (strtof(text, &endptr) != 10.0 || endptr != text + 3)
    return -7;
  text = "-010";
  if (strtof(text, &endptr) != -10.0 || endptr != text + 4)
    return -8;
  text = "1.0";
  if (strtof(text, &endptr) != 1.0 || endptr != text + 3)
    return -9;
  text = "-1.0";
  if (strtof(text, &endptr) != -1.0 || endptr != text + 4)
    return -10;
  text = "01.0";
  if (strtof(text, &endptr) != 1.0 || endptr != text + 4)
    return -11;
  text = "-01.0";
  if (strtof(text, &endptr) != -1.0 || endptr != text + 5)
    return -12;
  text = "10.0";
  if (strtof(text, &endptr) != 10.0 || endptr != text + 4)
    return -13;
  text = "-10.0";
  if (strtof(text, &endptr) != -10.0 || endptr != text + 5)
    return -14;
  text = "010.0";
  if (strtof(text, &endptr) != 10.0 || endptr != text + 5)
    return -15;
  text = "-010.0";
  if (strtof(text, &endptr) != -10.0 || endptr != text + 6)
    return -16;
  text = "1.5";
  if (strtof(text, &endptr) != 1.5 || endptr != text + 3)
    return -17;
  text = "-1.5";
  if (strtof(text, &endptr) != -1.5 || endptr != text + 4)
    return -18;
  text = "01.5";
  if (strtof(text, &endptr) != 1.5 || endptr != text + 4)
    return -19;
  text = "-01.5";
  if (strtof(text, &endptr) != -1.5 || endptr != text + 5)
    return -20;
  text = "10.5";
  if (strtof(text, &endptr) != 10.5 || endptr != text + 4)
    return -21;
  text = "-10.5";
  if (strtof(text, &endptr) != -10.5 || endptr != text + 5)
    return -22;
  text = "010.5";
  if (strtof(text, &endptr) != 10.5 || endptr != text + 5)
    return -23;
  text = "-010.5";
  if (strtof(text, &endptr) != -10.5 || endptr != text + 6)
    return -24;
  text = "  +123.456e7with text right after";
  if (strtof(text, &endptr) != 1234560000.0 || endptr != text + 12)
    return -25;
  text = "Text before a number 123.456";
  if (strtof(text, &endptr) != 0.0 || endptr != text + 0)
    return -26;
  text = "1.5";
  if (strtof(text, NULL) != 1.5)
    return -27;
  return 0;
}

int test_strtoul() {
  char *text = "0xcccccccc";
  char *endptr;
  if (strtoul(text, &endptr, 16) != 3435973836 || endptr != text + 10) {
    return -1;
  }
  text = "12345";
  if (strtoul(text, &endptr, 10) != 12345UL || endptr != text + 5) {
    return -2;
  }
  text = "123abc";
  if (strtoul(text, &endptr, 10) != 123UL || endptr != text + 3) {
    return -3;
  }
  text = "abc";
  if (strtoul(text, &endptr, 10) != 0UL || endptr != text) {
    return -4;
  }
  text = "-1";
  if (strtoul(text, &endptr, 10) != (unsigned long)-1 || endptr != text + 2) {
    return -5;
  }
  text = "Ff";
  if (strtoul(text, &endptr, 16) != 255UL || endptr != text + 2) {
    return -6;
  }
  text = "   +42abc";
  if (strtoul(text, &endptr, 10) != 42UL || endptr != text + 6) {
    return -7;
  }
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // Test for overflow. "4294967296" is ULONG_MAX + 1 on a 32-bit system.
  text = "4294967296";
  if (strtoul(text, &endptr, 10) != 4294967295 || endptr != text + 10) {
    return -8;
  }
#endif
  text = "4294967295";
  if (strtoul(text, &endptr, 10) != 4294967295 || endptr != text + 10) {
    return -9;
  }
  text = "15";
  if (strtoul(text, &endptr, 0) != 15UL || endptr != text + 2) {
    return -10;
  }
  text = "017"; // octal: 1*8 + 7 = 15
  if (strtoul(text, &endptr, 0) != 15UL || endptr != text + 3) {
    return -11;
  }
  text = "0x0F";
  if (strtoul(text, &endptr, 0) != 15UL || endptr != text + 4) {
    return -12;
  }
  text = "";
  if (strtoul(text, &endptr, 10) != 0UL || endptr != text) {
    return -13;
  }
  text = "   ";
  if (strtoul(text, &endptr, 10) != 0UL || endptr != text) {
    return -14;
  }
  text = "1101"; // binary: 8 + 4 + 1 = 13
  if (strtoul(text, &endptr, 2) != 13UL || endptr != text + 4) {
    return -15;
  }
  text = "zZ"; // base 36: 35*36 + 35 = 1295
  if (strtoul(text, &endptr, 36) != 1295UL || endptr != text + 2) {
    return -16;
  }
  text = "77"; // octal: 7*8 + 7 = 63
  if (strtoul(text, &endptr, 8) != 63UL || endptr != text + 2) {
    return -17;
  }
  return 0;
}

#ifdef DEFINE_ME_WHEN_BUILDING_ON_MACOS
#define MAX_LONG 9223372036854775807
#else
#define MAX_LONG 2147483647
#endif

int test_strtol() {
  const char *p = "10 200000000000000000000000000000  30   -40    junk";
  long res[] = {10, MAX_LONG, 30, -40, 0};
  int count = sizeof(res) / sizeof(long);
  for (int i = 0; i < count; i++) {
    char *endp = NULL;
    long l = strtol(p, &endp, 10);
    if (p == endp)
      break;
    p = endp;
    if (res[i] != l) {
      return -(i + 1);
    }
  }
  p = "-";
  long l = strtol(p, NULL, 0);
  if (l != 0) {
    return -count;
  }
  p = "+";
  l = strtol(p, NULL, 0);
  if (l != 0) {
    return -(count + 1);
  }
  p = "+-+";
  l = strtol(p, NULL, 0);
  if (l != 0) {
    return -(count + 2);
  }
  p = "0x123 +0x123 -0x123";
  long res2[] = {291, 291, -291};
  int count2 = sizeof(res2) / sizeof(long);
  for (int i = 0; i < count2; i++) {
    char *endp = NULL;
    l = strtol(p, &endp, 16);
    if (p == endp)
      break;
    p = endp;
    if (res2[i] != l) {
      return -(count + 2 + i + 1);
    }
  }
  return 0;
}

int test_mktemp() {
  char name[] = "/usr/tmpXXXXXX";
  char *res = mktemp(name);
  if (res != name || strncmp(name, "/usr/tmp", 8) != 0 || strlen(name) != 14 ||
      strcmp(name + 8, "XXXXXX") == 0) {
    return -1;
  }
  for (int i = 8; i < 14; i++) {
    char c = name[i];
    if (!((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
          (c >= '0' && c <= '9'))) {
      return -2;
    }
  }
  // Only mkstemp() needs the folder to exist.
  char missing[] = "/does/not/existXXXXXX";
  if (mktemp(missing) != missing || strcmp(missing + 15, "XXXXXX") == 0) {
    return -3;
  }
  // With no X's, it can only be the name given, which here is taken.
  char taken[] = "/usr";
  if (mktemp(taken) != NULL || errno != EEXIST) {
    return -4;
  }
  return 0;
}

int test_basename() {
  const char *cases[][2] = {
      {"/a/b/c", "c"}, {"/a/b/", "b"}, {"c", "c"},
      {"/", "/"},      {"///", "/"},   {"", "."},
  };
  for (int i = 0; i < (int)(sizeof(cases) / sizeof(cases[0])); i++) {
    char path[16];
    strcpy(path, cases[i][0]);
    if (strcmp(basename(path), cases[i][1]) != 0) {
      return -(i + 1);
    }
  }
  if (strcmp(basename(NULL), ".") != 0) {
    return -10;
  }
  return 0;
}

int test_getpeername() {
  struct sockaddr_in addr;
  socklen_t len = sizeof(addr);
  if (getpeername(1000, (struct sockaddr *)&addr, &len) != -1 ||
      errno != EBADF) {
    return -1;
  }
  // A UDP socket with no connect() has no peer.
  int s = socket(AF_INET, SOCK_DGRAM, 0);
  if (s < 0) {
    return -2;
  }
  int res = getpeername(s, (struct sockaddr *)&addr, &len);
  int err = errno;
  close(s);
  if (res != -1 || err != ENOTCONN) {
    return -3;
  }
  return 0;
}

int test_gethostbyname() {
  // localhost comes from /etc/hosts, so works offline.
  struct hostent *h = gethostbyname("localhost");
  if (h == NULL || h->h_addrtype != AF_INET || h->h_length != 4 ||
      strcmp(h->h_name, "localhost") != 0 ||
      *(in_addr_t *)h->h_addr_list[0] != htonl(INADDR_LOOPBACK)) {
    return -1;
  }
  h_errno = 0;
  if (gethostbyname("example.invalid") != NULL || h_errno != HOST_NOT_FOUND) {
    return -2;
  }
  return 0;
}

int test_dlsym_main_only() {
  // Only the main executable: this function is there, malloc isn't.
  if (dlsym(RTLD_MAIN_ONLY, "test_dlsym_main_only") !=
      (void *)test_dlsym_main_only) {
    return -1;
  }
  if (dlsym(RTLD_MAIN_ONLY, "malloc") != NULL || dlerror() == NULL) {
    return -2;
  }
  return 0;
}

int test_connect_udp() {
  // Learning one's own address: offline, a broadcast is unreachable.
  // sin_len is left unset, which iOS ignores.
  int s;
  struct sockaddr_in addr;
  memset(&addr, 0, sizeof(addr));
  addr.sin_len = 0xab;
  addr.sin_family = AF_INET;
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // A Mac running this is online.
  s = socket(AF_INET, SOCK_DGRAM, 0);
  addr.sin_port = htons(80);
  addr.sin_addr.s_addr = htonl(INADDR_BROADCAST);
  int res = connect(s, (struct sockaddr *)&addr, sizeof(addr));
  int err = errno;
  close(s);
  if (res != -1 || err != ENETUNREACH) {
    return -1;
  }
#endif
  // A receiver on this machine, then a socket connected to it.
  int r = socket(AF_INET, SOCK_DGRAM, 0);
  addr.sin_port = 0;
  addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
  socklen_t len = sizeof(addr);
  if (bind(r, (struct sockaddr *)&addr, sizeof(addr)) != 0 ||
      getsockname(r, (struct sockaddr *)&addr, &len) != 0) {
    close(r);
    return -2;
  }
  s = socket(AF_INET, SOCK_DGRAM, 0);
  int ret = 0;
  struct sockaddr_in peer;
  len = sizeof(peer);
  char buf[4] = {0};
  if (send(s, "x", 1, 0) != -1 || errno != EDESTADDRREQ) {
    ret = -3;
  } else if (connect(s, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
    ret = -4;
  } else if (getpeername(s, (struct sockaddr *)&peer, &len) != 0 ||
             peer.sin_port != addr.sin_port) {
    ret = -5;
  } else if (send(s, "hi", 2, 0) != 2) {
    ret = -6;
  } else {
    // Give the datagram time to arrive (the socket may be non-blocking).
    int n = -1;
    for (int i = 0; i < 100 && n < 0; i++) {
      n = recv(r, buf, sizeof(buf), MSG_DONTWAIT);
      if (n < 0) {
        usleep(10000);
      }
    }
    if (n != 2 || memcmp(buf, "hi", 2) != 0) {
      ret = -7;
    }
  }
  close(s);
  close(r);
  return ret;
}

static void *udp_wait_sender(void *arg) {
  usleep(20000);
  int s = socket(AF_INET, SOCK_DGRAM, 0);
  struct sockaddr_in me;
  memset(&me, 0, sizeof(me));
  me.sin_family = AF_INET;
  me.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
  bind(s, (struct sockaddr *)&me, sizeof(me));
  sendto(s, "hi", 2, 0, arg, sizeof(struct sockaddr_in));
  close(s);
  return NULL;
}

int test_recvfrom_blocking() {
  int r = socket(AF_INET, SOCK_DGRAM, 0);
  struct sockaddr_in addr;
  memset(&addr, 0, sizeof(addr));
  addr.sin_family = AF_INET;
  addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
  socklen_t len = sizeof(addr);
  if (bind(r, (struct sockaddr *)&addr, sizeof(addr)) != 0 ||
      getsockname(r, (struct sockaddr *)&addr, &len) != 0) {
    close(r);
    return -1;
  }
  // Nothing arrives: the wait ends at the timeout.
  struct timeval tv = {0, 50000};
  int ret = 0;
  char buf[4] = {0};
  time_t start = time(NULL);
  if (setsockopt(r, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv)) != 0) {
    ret = -2;
  } else if (recv(r, buf, sizeof(buf), 0) != -1 || errno != EAGAIN ||
             time(NULL) - start > 2) {
    ret = -3;
  }
  // Another thread's datagram ends the wait.
  pthread_t thread;
  tv.tv_usec = 0;
  if (ret == 0 &&
      (setsockopt(r, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv)) != 0 ||
       pthread_create(&thread, NULL, udp_wait_sender, &addr) != 0)) {
    ret = -4;
  } else if (ret == 0) {
    int n = recv(r, buf, sizeof(buf), 0);
    pthread_join(thread, NULL);
    if (n != 2 || memcmp(buf, "hi", 2) != 0) {
      ret = -5;
    }
  }
  close(r);
  return ret;
}

int test_strtoll() {
  const char *p = "8589934592 -8589934592 99999999999999999999 7x";
  long long res[] = {8589934592LL, -8589934592LL, 9223372036854775807LL, 7};
  int count = sizeof(res) / sizeof(long long);
  for (int i = 0; i < count; i++) {
    char *endp = NULL;
    long long l = strtoll(p, &endp, 10);
    if (p == endp || res[i] != l) {
      return -(i + 1);
    }
    p = endp;
  }
  if (*p != 'x') {
    return -(count + 1);
  }
  if (strtoll("0x1ffffffff", NULL, 0) != 0x1ffffffffLL) {
    return -(count + 2);
  }
  return 0;
}

// This is a simplified version of test_strtol()
int test_wcstol() {
  const wchar_t *subjects[] = {L"10", L"200000000000000000000000000000",
                               L"  30", L"   -40"};
  long res[] = {10, MAX_LONG, 30, -40};
  int count = sizeof(res) / sizeof(long);
  for (int i = 0; i < count; i++) {
    long l = wcstol(subjects[i], NULL, 10);
    if (res[i] != l) {
      return -(i + 1);
    }
  }
  long l;
  const wchar_t *subjects2[] = {L"0x123", L"+0x123", L"-0x123"};
  long res2[] = {291, 291, -291};
  int count2 = sizeof(res2) / sizeof(long);
  for (int i = 0; i < count2; i++) {
    l = wcstol(subjects2[i], NULL, 16);
    if (res2[i] != l) {
      return -(count + 2 + i + 1);
    }
  }
  return 0;
}

int test_getcwd_chdir() {
  char buf[256];
  char *buf2 = getcwd(buf, sizeof buf);
  if (!buf2 || buf2 != buf || strcmp("/", buf))
    return -1;

  if (!chdir("does_not_exist") || !chdir("/does/not/exist"))
    return -1;

  if (chdir("/var/"))
    return -1;

  if (chdir("mobile/Applications"))
    return -1;

  char *buf3 = getcwd(NULL, 0);
  if (!buf3 || strcmp("/var/mobile/Applications", buf3))
    return -1;
  free(buf3);

  char *buf5 = getcwd(buf, 4); // too small
  if (buf5)
    return -1;

  if (chdir(".."))
    return -1;

  char *buf6 = getcwd(buf, sizeof buf);
  if (!buf6 || buf6 != buf || strcmp("/var/mobile", buf6))
    return -1;

  FILE *fake_file = fopen("TestApp", "r"); // doesn't exist in this directory
  if (fake_file) {
    fclose(fake_file);
    return -1;
  }

  if (chdir("Applications/00000000-0000-0000-0000-000000000000/TestApp.app"))
    return -1;

  if (!chdir("TestApp")) // isn't a directory
    return -1;

  FILE *real_file = fopen("TestApp", "r");
  if (!real_file)
    return -1;
  fclose(real_file);

  if (chdir("/"))
    return -1;

  return 0;
}

sem_t *semaphore;
int shared_int = 0;

void sem_thread_func() {
  while (1) {
    if (sem_trywait(semaphore) == -1) {
      return;
    }
    shared_int = -1;
    sem_post(semaphore);
    usleep(100);
  }
}

int test_sem() {
  semaphore = sem_open("sem_test", O_CREAT, 0644, 1);
  if (semaphore == SEM_FAILED) {
    printf("Error opening semaphore\n");
    return -1;
  }

  pthread_t *my_thread = (pthread_t *)malloc(sizeof(pthread_t));
  pthread_create(my_thread, NULL, (void *)sem_thread_func, NULL);
  usleep(200);

  sem_wait(semaphore);

  shared_int = 1;
  usleep(200);

  sem_close(semaphore);
  sem_unlink("sem_test");
  if (shared_int != 1) {
    return -1;
  }

  // Check that reopen is fine
  semaphore = sem_open("sem_test", O_CREAT, 0644, 1);
  if (semaphore == SEM_FAILED) {
    printf("Error opening semaphore\n");
    return -1;
  }

  // Sem @ 0
  if (sem_trywait(semaphore) == -1) {
    return -1;
  }

  // Sem still @ 0, should not lock
  if (sem_trywait(semaphore) == 0) {
    return -1;
  }

  // Sem @ 1, should be able to relock
  sem_post(semaphore);
  if (sem_trywait(semaphore) == -1) {
    return -1;
  }

  sem_close(semaphore);
  sem_unlink("sem_test");
  return 0;
}

int test_sem_open_excl() {
  sem_t *a = sem_open("sem_excl_test", O_CREAT | O_EXCL, 0600, 0);
  if (a == SEM_FAILED) {
    return -1;
  }
  // FMOD retries with a new name when this fails.
  errno = 0;
  sem_t *b = sem_open("sem_excl_test", O_CREAT | O_EXCL, 0600, 0);
  if (b != SEM_FAILED || errno != EEXIST) {
    return -2;
  }
  sem_close(a);
  // Without O_EXCL, the existing one opens.
  sem_t *c = sem_open("sem_excl_test", O_CREAT, 0600, 0);
  if (c == SEM_FAILED) {
    return -3;
  }
  sem_close(c);
  sem_unlink("sem_excl_test");
  return 0;
}

sem_t *mt_semaphore;

void mtsem_thread() {
  sem_wait(mt_semaphore);
  sem_post(mt_semaphore);
}

int test_mtsem() {
  mt_semaphore = sem_open("mtsem_test", O_CREAT, 0644, 0);
  if (mt_semaphore == SEM_FAILED) {
    printf("Error opening semaphore\n");
    return -1;
  }

  pthread_t *my_thread = (pthread_t *)malloc(sizeof(pthread_t));
  pthread_create(my_thread, NULL, (void *)mtsem_thread, NULL);

  pthread_t *my_thread2 = (pthread_t *)malloc(sizeof(pthread_t));
  pthread_create(my_thread2, NULL, (void *)mtsem_thread, NULL);

  usleep(1);
  usleep(1);

  sem_post(mt_semaphore);
  pthread_join(*my_thread, NULL);
  pthread_join(*my_thread2, NULL);
  return 0;
}

sem_t *cancel_sem;
int cancel_sem_returned;

void *cancel_sem_thread(void *arg) {
  sem_wait(cancel_sem);
  cancel_sem_returned = 1;
  return NULL;
}

int test_sem_wait_cancel() {
  cancel_sem = sem_open("cancel_sem_test", O_CREAT, 0644, 0);
  if (cancel_sem == SEM_FAILED)
    return -1;
  pthread_t thread;
  pthread_create(&thread, NULL, cancel_sem_thread, NULL);
  usleep(1000); // Let it block in sem_wait.
  pthread_cancel(thread);
  void *result = NULL;
  pthread_join(thread, &result);
  sem_close(cancel_sem);
  sem_unlink("cancel_sem_test");
  // PTHREAD_CANCELED is (void *)1 on Darwin.
  if (cancel_sem_returned || result != (void *)1)
    return -2;
  return 0;
}

static int cleanup_ran = 0;
static void cleanup_handler(void *arg) { cleanup_ran = *(int *)arg; }
static void *cleanup_thread(void *arg) {
  static int value = 42;
  pthread_cleanup_push(cleanup_handler, &value);
  pthread_exit((void *)7);
  pthread_cleanup_pop(0);
  return NULL;
}

// pthread_exit runs the cleanup handlers (Darwin's macro writes them into
// the pthread_t), and joining no thread gives ESRCH.
int test_pthread_cleanup_push() {
  pthread_t thread;
  pthread_create(&thread, NULL, cleanup_thread, NULL);
  void *result = NULL;
  pthread_join(thread, &result);
  if (cleanup_ran != 42 || result != (void *)7)
    return -1;
  if (pthread_join(NULL, NULL) != ESRCH)
    return -2;
  return 0;
}

sem_t *thread_suspend_semaphore;
sem_t *thread_suspend_ready;
int thread_suspend_flag = 0;

void *thread_suspend_thread_func(void *arg) {
  sem_post(thread_suspend_ready);
  sem_wait(thread_suspend_semaphore);
  thread_suspend_flag = 1;
  return NULL;
}

int test_thread_suspend_resume() {
  thread_suspend_flag = 0;

  thread_suspend_semaphore = sem_open("thread_suspend_test", O_CREAT, 0644, 0);
  if (thread_suspend_semaphore == SEM_FAILED) {
    printf("Error opening semaphore\n");
    return -1;
  }
  thread_suspend_ready = sem_open("thread_suspend_ready", O_CREAT, 0644, 0);
  if (thread_suspend_ready == SEM_FAILED) {
    sem_close(thread_suspend_semaphore);
    sem_unlink("thread_suspend_test");
    printf("Error opening ready semaphore\n");
    return -2;
  }

  pthread_t thr;
  if (pthread_create(&thr, NULL, thread_suspend_thread_func, NULL) != 0)
    return -3;

  // Wait until the worker has reached sem_wait().
  sem_wait(thread_suspend_ready);

  mach_port_t thr_port = pthread_mach_thread_np(thr);
  if (thread_suspend(thr_port) != KERN_SUCCESS)
    return -4;

  // Check that run_state reports TH_STATE_WAITING while suspended.
  thread_basic_info_data_t thr_info;
  mach_msg_type_number_t info_count = THREAD_BASIC_INFO_COUNT;
  if (thread_info(thr_port, THREAD_BASIC_INFO, (thread_info_t)&thr_info,
                  &info_count) != KERN_SUCCESS)
    return -5;
  if (thr_info.run_state != TH_STATE_WAITING)
    return -6;

  // Post the semaphore while the thread is suspended - it should not wake up.
  sem_post(thread_suspend_semaphore);
  sched_yield();

  if (thread_suspend_flag != 0)
    return -7;

  if (thread_resume(thr_port) != KERN_SUCCESS)
    return -8;

  pthread_join(thr, NULL);

  if (thread_suspend_flag != 1)
    return -9;

  sem_close(thread_suspend_semaphore);
  sem_unlink("thread_suspend_test");
  sem_close(thread_suspend_ready);
  sem_unlink("thread_suspend_ready");
  return 0;
}

int done = 0, done2 = 0;
pthread_mutex_t m;
pthread_cond_t c, c2;

void thr_exit() {
  pthread_mutex_lock(&m);
  done = 1;
  pthread_cond_signal(&c);
  pthread_mutex_unlock(&m);
}

void *child(void *arg) {
  thr_exit();
  return NULL;
}

void *child2(void *arg) {
  pthread_mutex_lock(&m);
  while (done2 == 0) {
    pthread_cond_wait(&c2, &m);
  }
  pthread_mutex_unlock(&m);
  return NULL;
}

void thr_join() {
  pthread_mutex_lock(&m);
  while (done == 0) {
    pthread_cond_wait(&c, &m);
  }
  pthread_mutex_unlock(&m);
}

int test_cond_var() {
  pthread_t p;

  pthread_mutex_init(&m, NULL);
  pthread_cond_init(&c, NULL);

  pthread_create(&p, NULL, child, NULL);
  thr_join();

  if (done != 1)
    return -1;

  // Should wake up all threads
  int result;
  pthread_t p1, p2, p3;
  result = pthread_cond_init(&c2, NULL);
  if (result != 0)
    return -2;
  pthread_create(&p1, NULL, child2, NULL);
  pthread_create(&p2, NULL, child2, NULL);
  pthread_create(&p3, NULL, child2, NULL);
  usleep(100);
  result = pthread_mutex_lock(&m);
  if (result != 0)
    return -3;
  done2 = 1;
  result = pthread_cond_broadcast(&c2);
  if (result != 0)
    return -4;
  result = pthread_mutex_unlock(&m);
  if (result != 0)
    return -5;
  pthread_join(p1, NULL);
  pthread_join(p2, NULL);
  pthread_join(p3, NULL);

  return 0;
}

pthread_mutex_t m_static = PTHREAD_MUTEX_INITIALIZER;
pthread_cond_t c_static = PTHREAD_COND_INITIALIZER,
               c2_static = PTHREAD_COND_INITIALIZER;

void thr_exit_static() {
  pthread_mutex_lock(&m_static);
  done = 1;
  pthread_cond_signal(&c_static);
  pthread_mutex_unlock(&m_static);
}

void *child_static(void *arg) {
  thr_exit_static();
  return NULL;
}

void *child2_static(void *arg) {
  pthread_mutex_lock(&m_static);
  while (done2 == 0) {
    pthread_cond_wait(&c2_static, &m_static);
  }
  pthread_mutex_unlock(&m_static);
  return NULL;
}

void thr_join_static() {
  pthread_mutex_lock(&m_static);
  while (done == 0) {
    pthread_cond_wait(&c_static, &m_static);
  }
  pthread_mutex_unlock(&m_static);
}

int test_cond_var_static() {
  pthread_t p;
  done = 0;
  done2 = 0;

  // We test that statically allocated cond vars and mutexes work
  // by using them without calling pthread_mutex_init and pthread_cond_init

  pthread_create(&p, NULL, child_static, NULL);
  thr_join_static();

  if (done != 1)
    return -1;

  // Should wake up all threads
  int result;
  pthread_t p1, p2, p3;
  pthread_create(&p1, NULL, child2_static, NULL);
  pthread_create(&p2, NULL, child2_static, NULL);
  pthread_create(&p3, NULL, child2_static, NULL);
  usleep(100);
  result = pthread_mutex_lock(&m_static);
  if (result != 0)
    return -2;
  done2 = 1;
  result = pthread_cond_broadcast(&c2_static);
  if (result != 0)
    return -3;
  result = pthread_mutex_unlock(&m_static);
  if (result != 0)
    return -4;
  pthread_join(p1, NULL);
  pthread_join(p2, NULL);
  pthread_join(p3, NULL);

  return 0;
}

// === pthread_cond_timedwait tests ===

struct timedwait_signaler_args {
  pthread_mutex_t *mu;
  pthread_cond_t *cv;
};

void *timedwait_signaler(void *arg) {
  struct timedwait_signaler_args *a = arg;
  usleep(20000); // 20ms - well before the 500ms deadline
  pthread_mutex_lock(a->mu);
  pthread_cond_signal(a->cv);
  pthread_mutex_unlock(a->mu);
  return NULL;
}

// Test : signal arrives before deadline - should return 0, not ETIMEDOUT
int test_cond_timedwait_signaled_before_timeout() {
  pthread_mutex_t mu;
  pthread_cond_t cv;
  if (pthread_mutex_init(&mu, NULL) != 0)
    return -1;
  if (pthread_cond_init(&cv, NULL) != 0)
    return -2;

  struct timedwait_signaler_args args = {&mu, &cv};
  pthread_t p;
  if (pthread_create(&p, NULL, timedwait_signaler, &args) != 0)
    return -3;

  struct timeval tv;
  gettimeofday(&tv, NULL);
  // Generous 500ms deadline
  struct timespec ts = {.tv_sec = tv.tv_sec,
                        .tv_nsec = tv.tv_usec * 1000 + 500000000};
  if (ts.tv_nsec >= 1000000000) {
    ts.tv_sec += 1;
    ts.tv_nsec -= 1000000000;
  }

  pthread_mutex_lock(&mu);
  int result = pthread_cond_timedwait(&cv, &mu, &ts);
  pthread_mutex_unlock(&mu);

  pthread_join(p, NULL);
  pthread_cond_destroy(&cv);
  pthread_mutex_destroy(&mu);

  if (result != 0)
    return -4;
  return 0;
}

// Test : deadline already in the past - should return ETIMEDOUT immediately
int test_cond_timedwait_past_deadline() {
  pthread_mutex_t mu;
  pthread_cond_t cv;
  if (pthread_mutex_init(&mu, NULL) != 0)
    return -1;
  if (pthread_cond_init(&cv, NULL) != 0)
    return -2;

  // Use a timestamp far in the past
  struct timespec ts = {.tv_sec = 1, .tv_nsec = 0};

  pthread_mutex_lock(&mu);
  int result = pthread_cond_timedwait(&cv, &mu, &ts);
  pthread_mutex_unlock(&mu);

  pthread_cond_destroy(&cv);
  pthread_mutex_destroy(&mu);

  if (result != ETIMEDOUT)
    return -3;
  return 0;
}

static struct timespec timespec_from_now_ms(int ms) {
  struct timeval tv;
  gettimeofday(&tv, NULL);
  struct timespec ts = {.tv_sec = tv.tv_sec,
                        .tv_nsec = tv.tv_usec * 1000 + ms * 1000000};
  while (ts.tv_nsec >= 1000000000) {
    ts.tv_sec += 1;
    ts.tv_nsec -= 1000000000;
  }
  return ts;
}

static long us_since(struct timeval *start) {
  struct timeval now;
  gettimeofday(&now, NULL);
  return (now.tv_sec - start->tv_sec) * 1000000 +
         (now.tv_usec - start->tv_usec);
}

void *timedwait_forever_waiter(void *arg) {
  struct timedwait_signaler_args *a = arg;
  pthread_mutex_lock(a->mu);
  pthread_cond_wait(a->cv, a->mu);
  pthread_mutex_unlock(a->mu);
  return NULL;
}

// Test: when every other thread is blocked indefinitely, a timedwait must
// still time out rather than being treated as a deadlock.
int test_cond_timedwait_times_out_when_all_blocked() {
  pthread_mutex_t mu, other_mu;
  pthread_cond_t cv, other_cv;
  if (pthread_mutex_init(&mu, NULL) != 0 ||
      pthread_mutex_init(&other_mu, NULL) != 0)
    return -1;
  if (pthread_cond_init(&cv, NULL) != 0 ||
      pthread_cond_init(&other_cv, NULL) != 0)
    return -2;

  struct timedwait_signaler_args other_args = {&other_mu, &other_cv};
  pthread_t p;
  if (pthread_create(&p, NULL, timedwait_forever_waiter, &other_args) != 0)
    return -3;
  usleep(10000); // let the other thread reach its wait

  struct timeval start;
  gettimeofday(&start, NULL);
  struct timespec ts = timespec_from_now_ms(50);
  pthread_mutex_lock(&mu);
  int result = pthread_cond_timedwait(&cv, &mu, &ts);
  pthread_mutex_unlock(&mu);
  long elapsed = us_since(&start);

  pthread_mutex_lock(&other_mu);
  pthread_cond_signal(&other_cv);
  pthread_mutex_unlock(&other_mu);
  pthread_join(p, NULL);

  pthread_cond_destroy(&cv);
  pthread_cond_destroy(&other_cv);
  pthread_mutex_destroy(&mu);
  pthread_mutex_destroy(&other_mu);

  if (result != ETIMEDOUT)
    return -4;
  if (elapsed < 40000)
    return -5;
  return 0;
}

void *timedwait_mutex_holder(void *arg) {
  struct timedwait_signaler_args *a = arg;
  pthread_mutex_lock(a->mu);
  usleep(100000); // hold the mutex past the waiter's deadline
  pthread_mutex_unlock(a->mu);
  return NULL;
}

// Test: if the deadline passes while another thread holds the mutex, the
// timed-out thread must wait for the mutex, then return ETIMEDOUT.
int test_cond_timedwait_timeout_waits_for_mutex() {
  pthread_mutex_t mu;
  pthread_cond_t cv;
  if (pthread_mutex_init(&mu, NULL) != 0)
    return -1;
  if (pthread_cond_init(&cv, NULL) != 0)
    return -2;

  struct timedwait_signaler_args args = {&mu, &cv};
  pthread_t p;
  struct timeval start;
  gettimeofday(&start, NULL);
  struct timespec ts = timespec_from_now_ms(20);
  pthread_mutex_lock(&mu);
  if (pthread_create(&p, NULL, timedwait_mutex_holder, &args) != 0)
    return -3;
  // The holder thread takes the mutex while this one waits.
  int result = pthread_cond_timedwait(&cv, &mu, &ts);
  long elapsed = us_since(&start);
  pthread_mutex_unlock(&mu);
  pthread_join(p, NULL);

  pthread_cond_destroy(&cv);
  pthread_mutex_destroy(&mu);

  if (result != ETIMEDOUT)
    return -4;
  if (elapsed < 90000)
    return -5;
  return 0;
}

struct timedwait_broadcast_args {
  pthread_mutex_t *mu;
  pthread_cond_t *cv;
  int ready;
};

void *timedwait_broadcast_waiter(void *arg) {
  struct timedwait_broadcast_args *a = arg;
  struct timeval tv;
  gettimeofday(&tv, NULL);
  struct timespec ts = {.tv_sec = tv.tv_sec,
                        .tv_nsec = tv.tv_usec * 1000 + 500000000};
  if (ts.tv_nsec >= 1000000000) {
    ts.tv_sec += 1;
    ts.tv_nsec -= 1000000000;
  }
  pthread_mutex_lock(a->mu);
  while (a->ready == 0)
    pthread_cond_timedwait(a->cv, a->mu, &ts);
  pthread_mutex_unlock(a->mu);
  return NULL;
}

// Test: broadcast wakes all timedwait threads
int test_cond_timedwait_broadcast() {
  pthread_mutex_t mu;
  pthread_cond_t cv;
  if (pthread_mutex_init(&mu, NULL) != 0)
    return -1;
  if (pthread_cond_init(&cv, NULL) != 0)
    return -2;

  struct timedwait_broadcast_args args = {&mu, &cv, 0};
  pthread_t p1, p2, p3;
  if (pthread_create(&p1, NULL, timedwait_broadcast_waiter, &args) != 0)
    return -3;
  if (pthread_create(&p2, NULL, timedwait_broadcast_waiter, &args) != 0)
    return -4;
  if (pthread_create(&p3, NULL, timedwait_broadcast_waiter, &args) != 0)
    return -5;

  usleep(50000); // let all three threads reach their waits
  pthread_mutex_lock(&mu);
  args.ready = 1;
  int result = pthread_cond_broadcast(&cv);
  pthread_mutex_unlock(&mu);

  if (result != 0)
    return -6;

  pthread_join(p1, NULL);
  pthread_join(p2, NULL);
  pthread_join(p3, NULL);

  pthread_cond_destroy(&cv);
  pthread_mutex_destroy(&mu);
  return 0;
}

// Test: timed-out state on a cond must not persist across calls. After one
// thread times out, a later signaled timedwait on the same cond must
// return 0, not ETIMEDOUT.
int test_cond_timedwait_flag_not_sticky() {
  pthread_mutex_t mu;
  pthread_cond_t cv;
  if (pthread_mutex_init(&mu, NULL) != 0)
    return -1;
  if (pthread_cond_init(&cv, NULL) != 0)
    return -2;

  // First call: force an immediate timeout.
  struct timespec past = {.tv_sec = 1, .tv_nsec = 0};
  pthread_mutex_lock(&mu);
  int first = pthread_cond_timedwait(&cv, &mu, &past);
  pthread_mutex_unlock(&mu);
  if (first != ETIMEDOUT)
    return -3;

  // Second call on the same cond: should be signaled and return 0.
  struct timedwait_signaler_args args = {&mu, &cv};
  pthread_t p;
  if (pthread_create(&p, NULL, timedwait_signaler, &args) != 0)
    return -4;

  struct timeval tv;
  gettimeofday(&tv, NULL);
  struct timespec ts = {.tv_sec = tv.tv_sec,
                        .tv_nsec = tv.tv_usec * 1000 + 500000000};
  if (ts.tv_nsec >= 1000000000) {
    ts.tv_sec += 1;
    ts.tv_nsec -= 1000000000;
  }

  pthread_mutex_lock(&mu);
  int second = pthread_cond_timedwait(&cv, &mu, &ts);
  pthread_mutex_unlock(&mu);

  pthread_join(p, NULL);
  pthread_cond_destroy(&cv);
  pthread_mutex_destroy(&mu);

  if (second != 0)
    return -5;
  return 0;
}

struct timedwait_sibling_args {
  pthread_mutex_t *mu;
  pthread_cond_t *cv;
  long sec_offset;
  long ns_offset; // must be < 1000000000
  int result;
};

void *timedwait_sibling_sleeper(void *arg) {
  (void)arg;
  usleep(200000);
  return NULL;
}

void *timedwait_sibling_waiter(void *arg) {
  struct timedwait_sibling_args *a = arg;
  struct timeval tv;
  gettimeofday(&tv, NULL);
  struct timespec ts = {.tv_sec = tv.tv_sec + a->sec_offset,
                        .tv_nsec = tv.tv_usec * 1000 + a->ns_offset};
  if (ts.tv_nsec >= 1000000000) {
    ts.tv_sec += 1;
    ts.tv_nsec -= 1000000000;
  }
  pthread_mutex_lock(a->mu);
  a->result = pthread_cond_timedwait(a->cv, a->mu, &ts);
  pthread_mutex_unlock(a->mu);
  return NULL;
}

// Test: when one waiter times out, other waiters on the same cond must
// still be reachable by a later signal - i.e. a timeout on one thread
// must not drop sibling waiters from the queue.
int test_cond_timedwait_sibling_not_dropped() {
  pthread_mutex_t mu;
  pthread_cond_t cv;
  if (pthread_mutex_init(&mu, NULL) != 0)
    return -1;
  if (pthread_cond_init(&cv, NULL) != 0)
    return -2;

  struct timedwait_sibling_args long_args = {&mu, &cv, 3, 0, -999};
  struct timedwait_sibling_args short_args = {&mu, &cv, 0, 100000000, -999};
  pthread_t p_long, p_short, p_sleeper;
  if (pthread_create(&p_long, NULL, timedwait_sibling_waiter, &long_args) != 0)
    return -3;
  usleep(20000); // let the long-deadline waiter enter the wait first
  if (pthread_create(&p_short, NULL, timedwait_sibling_waiter, &short_args) !=
      0)
    return -4;
  // A thread unrelated to the cond var - keeps the scheduler ticking while
  // the waiters are blocked on Condition, and verifies that sibling fallout
  // from the timeout doesn't leak to unrelated threads.
  if (pthread_create(&p_sleeper, NULL, timedwait_sibling_sleeper, NULL) != 0)
    return -8;

  // Join the short waiter first. This forces the scheduler to actually
  // process short's timeout before we signal, so the bug path (which
  // clears the entire waiting queue on timeout) has a chance to fire.
  pthread_join(p_short, NULL);
  if (short_args.result != ETIMEDOUT)
    return -5;

  // Now signal. The long waiter must still be reachable.
  pthread_mutex_lock(&mu);
  int res = pthread_cond_signal(&cv);
  pthread_mutex_unlock(&mu);
  if (res != 0)
    return -6;

  pthread_join(p_long, NULL);
  pthread_join(p_sleeper, NULL);
  pthread_cond_destroy(&cv);
  pthread_mutex_destroy(&mu);

  if (long_args.result != 0)
    return -7;
  return 0;
}

// === end pthread_cond_timedwait tests ===

pthread_mutex_t normal_mutex;
int normal_unlock_res = -1;

void *normal_unlocker(void *arg) {
  normal_unlock_res = pthread_mutex_unlock(&normal_mutex);
  return NULL;
}

int test_pthread_mutex_normal() {
  pthread_mutexattr_t attr;
  if (pthread_mutexattr_init(&attr) != 0)
    return -1;
  if (pthread_mutexattr_settype(&attr, PTHREAD_MUTEX_NORMAL) != 0)
    return -2;
  if (pthread_mutex_init(&normal_mutex, &attr) != 0)
    return -3;
  if (pthread_mutexattr_destroy(&attr) != 0)
    return -4;

  if (pthread_mutex_lock(&normal_mutex) != 0)
    return -5;

  pthread_t p;
  if (pthread_create(&p, NULL, normal_unlocker, NULL) != 0)
    return -6;
  if (pthread_join(p, NULL) != 0)
    return -7;

  // Unlocking it again, while unlocked, succeeds too.
  if (pthread_mutex_unlock(&normal_mutex) != 0)
    return -10;

  if (pthread_mutex_destroy(&normal_mutex) != 0)
    return -8;

  if (normal_unlock_res != 0)
    return -9;

  return 0;
}

pthread_mutex_t recursive_mutex;
int recursive_trylock_res = -1;

void *recursive_trylocker(void *arg) {
  recursive_trylock_res = pthread_mutex_trylock(&recursive_mutex);
  return NULL;
}

int test_pthread_mutex_recursive_trylock() {
  pthread_mutexattr_t attr;
  if (pthread_mutexattr_init(&attr) != 0)
    return -1;
  if (pthread_mutexattr_settype(&attr, PTHREAD_MUTEX_RECURSIVE) != 0)
    return -2;
  if (pthread_mutex_init(&recursive_mutex, &attr) != 0)
    return -3;
  if (pthread_mutexattr_destroy(&attr) != 0)
    return -4;

  if (pthread_mutex_trylock(&recursive_mutex) != 0)
    return -5;

  if (pthread_mutex_trylock(&recursive_mutex) != 0)
    return -6;

  pthread_t p;
  if (pthread_create(&p, NULL, recursive_trylocker, NULL) != 0)
    return -7;
  if (pthread_join(p, NULL) != 0)
    return -8;

  if (recursive_trylock_res != EBUSY)
    return -9;

  if (pthread_mutex_unlock(&recursive_mutex) != 0)
    return -10;
  if (pthread_mutex_unlock(&recursive_mutex) != 0)
    return -11;

  if (pthread_mutex_destroy(&recursive_mutex) != 0)
    return -12;

  return 0;
}

// === NSConditionLock tests ===

// Condition values used by the producer/consumer test below.
#define NSCL_NO_DATA 0
#define NSCL_HAS_DATA 1
#define NSCL_PC_ITERATIONS 5

// init defaults the condition to 0, while initWithCondition: sets it.
int test_NSConditionLock_init() {
  NSConditionLock *lock = [[NSConditionLock alloc] init];
  if (lock == nil)
    return -1;
  if ([lock condition] != 0)
    return -2;
  [lock release];

  NSConditionLock *lock_with_condition =
      [[NSConditionLock alloc] initWithCondition:42];
  if (lock_with_condition == nil)
    return -3;
  if ([lock_with_condition condition] != 42)
    return -4;
  [lock_with_condition release];
  return 0;
}

// Plain lock/unlock ignores the condition, while unlockWithCondition: sets it.
int test_NSConditionLock_lock_unlock() {
  NSConditionLock *lock = [[NSConditionLock alloc] initWithCondition:1];

  [lock lock];
  if ([lock condition] != 1)
    return -1;
  [lock unlock];
  if ([lock condition] != 1)
    return -2;

  [lock lock];
  [lock unlockWithCondition:7];
  if ([lock condition] != 7)
    return -3;

  [lock release];
  return 0;
}

// tryLockWhenCondition: only succeeds when the condition matches, and never
// blocks.
int test_NSConditionLock_tryLockWhenCondition() {
  NSConditionLock *lock = [[NSConditionLock alloc] initWithCondition:1];

  if ([lock tryLockWhenCondition:2])
    return -1;
  if (![lock tryLockWhenCondition:1])
    return -2;
  [lock unlockWithCondition:2];

  if (![lock tryLockWhenCondition:2])
    return -3;
  [lock unlockWithCondition:2];

  [lock release];
  return 0;
}

NSConditionLock *nscl_trylock_lock;
sem_t *nscl_trylock_acquired;
sem_t *nscl_trylock_release;

void *nsconditionlock_holder(void *arg) {
  (void)arg;
  [nscl_trylock_lock lock];
  sem_post(nscl_trylock_acquired);
  sem_wait(nscl_trylock_release);
  [nscl_trylock_lock unlock];
  return NULL;
}

// tryLock succeeds when the lock is free and fails when another thread holds
// it, without blocking.
int test_NSConditionLock_tryLock_contended() {
  nscl_trylock_lock = [[NSConditionLock alloc] init];

  if (![nscl_trylock_lock tryLock])
    return -1;
  [nscl_trylock_lock unlock];

  nscl_trylock_acquired = sem_open("nscl_trylock_acquired", O_CREAT, 0644, 0);
  if (nscl_trylock_acquired == SEM_FAILED)
    return -2;
  nscl_trylock_release = sem_open("nscl_trylock_release", O_CREAT, 0644, 0);
  if (nscl_trylock_release == SEM_FAILED)
    return -3;

  pthread_t p;
  if (pthread_create(&p, NULL, nsconditionlock_holder, NULL) != 0)
    return -4;

  // Wait until the other thread holds the lock.
  sem_wait(nscl_trylock_acquired);

  // tryLock must fail because the lock is held by another thread.
  if ([nscl_trylock_lock tryLock])
    return -5;

  // Let the holder release the lock and finish.
  sem_post(nscl_trylock_release);
  if (pthread_join(p, NULL) != 0)
    return -6;

  if (![nscl_trylock_lock tryLock])
    return -7;
  [nscl_trylock_lock unlock];

  sem_close(nscl_trylock_acquired);
  sem_unlink("nscl_trylock_acquired");
  sem_close(nscl_trylock_release);
  sem_unlink("nscl_trylock_release");
  [nscl_trylock_lock release];
  return 0;
}

NSConditionLock *nscl_pc_lock;
int nscl_pc_buffer;
int nscl_pc_consumed_sum;

void *nsconditionlock_producer(void *arg) {
  (void)arg;
  for (int i = 0; i < NSCL_PC_ITERATIONS; i++) {
    [nscl_pc_lock lockWhenCondition:NSCL_NO_DATA];
    nscl_pc_buffer = i;
    [nscl_pc_lock unlockWithCondition:NSCL_HAS_DATA];
  }
  return NULL;
}

// lockWhenCondition:/unlockWithCondition: hand off a single-slot buffer between
// a producer thread and the consuming main thread, blocking until the awaited
// condition is set.
int test_NSConditionLock_producer_consumer() {
  nscl_pc_lock = [[NSConditionLock alloc] initWithCondition:NSCL_NO_DATA];
  nscl_pc_consumed_sum = 0;

  pthread_t producer;
  if (pthread_create(&producer, NULL, nsconditionlock_producer, NULL) != 0)
    return -1;

  for (int i = 0; i < NSCL_PC_ITERATIONS; i++) {
    // Blocks until the producer makes data available.
    [nscl_pc_lock lockWhenCondition:NSCL_HAS_DATA];
    nscl_pc_consumed_sum += nscl_pc_buffer;
    [nscl_pc_lock unlockWithCondition:NSCL_NO_DATA];
  }

  if (pthread_join(producer, NULL) != 0)
    return -2;

  int expected = 0;
  for (int i = 0; i < NSCL_PC_ITERATIONS; i++)
    expected += i;
  if (nscl_pc_consumed_sum != expected)
    return -3;

  [nscl_pc_lock release];
  return 0;
}

@interface NSThreadStatusTarget : NSObject {
@public
  volatile int started;
  volatile int should_finish;
}
- (void)run:(id)unused;
@end

@implementation NSThreadStatusTarget
- (void)run:(id)unused {
  started = 1;
  while (!should_finish)
    usleep(1000);
}
@end

void *nsthread_status_pthread(void *arg) {
  // A thread not started by NSThread gets an NSThread from currentThread.
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSThread *thread = [NSThread currentThread];
  *(int *)arg = [thread isExecuting] && ![thread isFinished] ? 0 : -1;
  [pool release];
  return NULL;
}

extern const double kCFAbsoluteTimeIntervalSince1970;
int test_kCFAbsoluteTimeIntervalSince1970() {
  return kCFAbsoluteTimeIntervalSince1970 == 978307200.0 ? 0 : -1;
}

int test_NSThread_isMainThread() {
  if (![[NSThread mainThread] isMainThread])
    return -1;
  if (![[NSThread currentThread] isMainThread])
    return -2;
  NSThread *t = [[NSThread alloc] initWithTarget:nil selector:NULL object:nil];
  int res = [t isMainThread] ? -3 : 0;
  [t release];
  return res;
}

int test_NSThread_isExecuting_isFinished() {
  // The main thread.
  NSThread *main_thread = [NSThread currentThread];
  if (![main_thread isExecuting] || [main_thread isFinished])
    return -1;

  // A thread started by NSThread.
  NSThreadStatusTarget *target = [NSThreadStatusTarget new];
  NSThread *thread = [[NSThread alloc] initWithTarget:target
                                             selector:@selector(run:)
                                               object:nil];
  if ([thread isExecuting] || [thread isFinished])
    return -2;
  [thread start];
  while (!target->started)
    usleep(1000);
  if (![thread isExecuting] || [thread isFinished])
    return -3;
  target->should_finish = 1;
  for (int i = 0; i < 5000 && ![thread isFinished]; i++)
    usleep(1000);
  if ([thread isExecuting] || ![thread isFinished])
    return -4;
  [thread release];
  [target release];

  // A thread created with pthread_create().
  int pthread_result = -1;
  pthread_t p;
  if (pthread_create(&p, NULL, nsthread_status_pthread, &pthread_result) != 0)
    return -5;
  if (pthread_join(p, NULL) != 0)
    return -6;
  if (pthread_result != 0)
    return -7;

  return 0;
}

int test_NSPort() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  int res = 0;

  // NSPort is abstract, so it makes an NSMachPort.
  NSPort *port = [NSPort port];
  if ([port class] != [NSMachPort class])
    res = -1;

  // The run loop keeps its ports.
  NSMachPort *machPort = [NSMachPort port];
  NSRunLoop *runLoop = [NSRunLoop currentRunLoop];
  NSUInteger before = [machPort retainCount];
  [runLoop addPort:machPort forMode:NSDefaultRunLoopMode];
  NSUInteger added = [machPort retainCount];
  if (res == 0 && added <= before)
    res = -2;
  [runLoop removePort:machPort forMode:NSDefaultRunLoopMode];
  if (res == 0 && [machPort retainCount] >= added)
    res = -3;

  [pool drain];
  return res;
}

@interface RunModeTarget : NSObject {
@public
  int ran;
}
- (void)ping;
@end

@implementation RunModeTarget
- (void)ping {
  ran = 1;
}
@end

void *run_mode_pthread(void *arg) {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  int *res = arg;
  NSRunLoop *runLoop = [NSRunLoop currentRunLoop];
  NSDate *start = [NSDate date];

  // With nothing attached, it can't run.
  if ([runLoop runMode:NSDefaultRunLoopMode beforeDate:[NSDate distantFuture]])
    *res = -1;

  // A port keeps it running until the date.
  [runLoop addPort:[NSMachPort port] forMode:NSDefaultRunLoopMode];
  if (*res == 0 &&
      ![runLoop runMode:NSDefaultRunLoopMode
             beforeDate:[NSDate dateWithTimeIntervalSinceNow:0.05]])
    *res = -2;

  // A performed selector is an input source: it returns once that has run,
  // well before the date.
  RunModeTarget *target = [RunModeTarget new];
  [target performSelector:@selector(ping)
                 onThread:[NSThread currentThread]
               withObject:nil
            waitUntilDone:NO];
  if (*res == 0 &&
      (![runLoop runMode:NSDefaultRunLoopMode
              beforeDate:[NSDate dateWithTimeIntervalSinceNow:10]] ||
       !target->ran))
    *res = -3;
  if (*res == 0 && [[NSDate date] timeIntervalSinceReferenceDate] -
                           [start timeIntervalSinceReferenceDate] >
                       5)
    *res = -4;

  [target release];
  [pool release];
  return NULL;
}

int test_NSRunLoop_runMode() {
  int res = 0;
  pthread_t p;
  if (pthread_create(&p, NULL, run_mode_pthread, &res) != 0 ||
      pthread_join(p, NULL) != 0)
    return -10;
  return res;
}

// For test_Foundation_small_gaps.
static NSCondition *g_condition;
static volatile int g_condition_flag;
void *condition_signal_pthread(void *arg) {
  [g_condition lock];
  g_condition_flag = 1;
  [g_condition signal];
  [g_condition unlock];
  return NULL;
}
void *cancel_perform_pthread(void *arg) {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  RunModeTarget *target = [RunModeTarget new];
  [target performSelector:@selector(ping) withObject:nil afterDelay:0];
  [NSObject cancelPreviousPerformRequestsWithTarget:target];
  [[NSRunLoop currentRunLoop]
         runMode:NSDefaultRunLoopMode
      beforeDate:[NSDate dateWithTimeIntervalSinceNow:0.1]];
  *(int *)arg = target->ran;
  [target release];
  [pool release];
  return NULL;
}

int test_Foundation_small_gaps() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  int res = 0;

  NSString *a = [NSString stringWithUTF8String:"a"];
  NSString *b = [NSString stringWithUTF8String:"b"];
  NSString *c = [NSString stringWithUTF8String:"c"];
  NSMutableDictionary *dict = [NSMutableDictionary new];
  [dict setObject:a forKey:a];
  [dict setObject:b forKey:b];
  [dict removeObjectsForKeys:[NSArray arrayWithObjects:a, c, nil]];
  if ([dict count] != 1 || [dict objectForKey:b] != b)
    res = -1;
  [dict release];

  NSFileManager *fm = [NSFileManager defaultManager];
  if (res == 0 &&
      (![fm isExecutableFileAtPath:NSHomeDirectory()] ||
       [fm isExecutableFileAtPath:[NSString
                                      stringWithUTF8String:"/does/not/exist"]]))
    res = -2;

  NSTimeZone *tz = [NSTimeZone timeZoneForSecondsFromGMT:5400];
  if (res == 0 &&
      ([tz secondsFromGMT] != 5400 ||
       ![[tz name] isEqualToString:[NSString stringWithUTF8String:"GMT+0130"]]))
    res = -3;

  if (res == 0 && strcmp(sel_getName(@selector(count)), "count") != 0)
    res = -4;

  // A cancelled request never runs.
  int ran = -1;
  pthread_t p;
  if (res == 0 &&
      (pthread_create(&p, NULL, cancel_perform_pthread, &ran) != 0 ||
       pthread_join(p, NULL) != 0 || ran != 0))
    res = -5;

  // Waiting times out without a signal, and wakes with one.
  g_condition = [NSCondition new];
  [g_condition lock];
  if (res == 0 &&
      [g_condition waitUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.05]])
    res = -6;
  g_condition_flag = 0;
  if (res == 0 && pthread_create(&p, NULL, condition_signal_pthread, NULL) != 0)
    res = -7;
  while (res == 0 && !g_condition_flag)
    [g_condition wait];
  [g_condition unlock];
  if (res == 0)
    pthread_join(p, NULL);
  [g_condition release];

  [pool drain];
  return res;
}

int test_NSCalendar() {
  NSCalendar *calendar =
      [[NSCalendar alloc] initWithCalendarIdentifier:NSGregorianCalendar];
  [calendar
      setTimeZone:[NSTimeZone
                      timeZoneWithName:[NSString stringWithUTF8String:"GMT"]]];

  // 2026-11-03 12:34:56, a Tuesday.
  NSDateComponents *components = [[NSDateComponents alloc] init];
  [components setYear:2026];
  [components setMonth:11];
  [components setDay:3];
  [components setHour:12];
  [components setMinute:34];
  [components setSecond:56];
  NSDate *date = [calendar dateFromComponents:components];
  [components release];
  if ([date timeIntervalSinceReferenceDate] != 815402096)
    return -1;
  NSUInteger units = NSYearCalendarUnit | NSMonthCalendarUnit |
                     NSDayCalendarUnit | NSHourCalendarUnit |
                     NSMinuteCalendarUnit | NSSecondCalendarUnit |
                     NSWeekdayCalendarUnit;
  components = [calendar components:units fromDate:date];
  if ([components year] != 2026 || [components month] != 11 ||
      [components day] != 3 || [components hour] != 12 ||
      [components minute] != 34 || [components second] != 56 ||
      [components weekday] != 3)
    return -2;

  // A month after January 31 is the end of February.
  NSDate *jan31 = [NSDate dateWithTimeIntervalSinceReferenceDate:791510400];
  NSDateComponents *month = [[NSDateComponents alloc] init];
  [month setMonth:1];
  NSDate *feb28 = [calendar dateByAddingComponents:month
                                            toDate:jan31
                                           options:0];
  [month release];
  if ([feb28 timeIntervalSinceReferenceDate] != 793929600)
    return -3;

  // From January 31 to March 1 is a month and a day.
  NSDate *mar1 = [NSDate dateWithTimeIntervalSinceReferenceDate:794016000];
  components = [calendar components:NSMonthCalendarUnit | NSDayCalendarUnit
                           fromDate:jan31
                             toDate:mar1
                            options:0];
  if ([components month] != 1 || [components day] != 1)
    return -4;

  // After 2038.
  NSDate *later = [NSDate dateWithTimeIntervalSinceReferenceDate:1245024000];
  components = [calendar components:units fromDate:later];
  if ([components year] != 2040 || [components month] != 6 ||
      [components day] != 15)
    return -5;

  [calendar release];
  return 0;
}

static int operation_log[8];
static volatile int operation_log_count;

@interface LoggingOperation : NSOperation {
@public
  int tag;
}
@end
@implementation LoggingOperation
- (void)main {
  operation_log[operation_log_count++] = tag;
}
@end

// Runs itself on its own thread, as concurrent operations do.
@interface ConcurrentOperation : NSOperation {
  BOOL executing;
  BOOL finished;
}
@end
@implementation ConcurrentOperation
- (BOOL)isConcurrent {
  return YES;
}
- (BOOL)isExecuting {
  return executing;
}
- (BOOL)isFinished {
  return finished;
}
- (void)start {
  NSString *key = [NSString stringWithUTF8String:"isExecuting"];
  [self willChangeValueForKey:key];
  executing = YES;
  [self didChangeValueForKey:key];
  NSThread *thread = [[NSThread alloc] initWithTarget:self
                                             selector:@selector(work:)
                                               object:nil];
  [thread start];
  [thread release];
}
- (void)work:(id)unused {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  usleep(10000);
  operation_log[operation_log_count++] = 9;
  NSString *executing_key = [NSString stringWithUTF8String:"isExecuting"];
  NSString *finished_key = [NSString stringWithUTF8String:"isFinished"];
  [self willChangeValueForKey:executing_key];
  [self willChangeValueForKey:finished_key];
  executing = NO;
  finished = YES;
  [self didChangeValueForKey:executing_key];
  [self didChangeValueForKey:finished_key];
  [pool release];
}
@end

@interface InvocationOperationTarget : NSObject
- (void)log:(id)object;
@end
@implementation InvocationOperationTarget
- (void)log:(id)object {
  operation_log[operation_log_count++] = object == nil ? 7 : 8;
}
@end

int test_NSOperationQueue() {
  NSOperationQueue *queue = [NSOperationQueue new];
  [queue setMaxConcurrentOperationCount:1];

  // b waits for c, added after it; d is cancelled, so it never runs.
  operation_log_count = 0;
  LoggingOperation *a = [LoggingOperation new];
  LoggingOperation *b = [LoggingOperation new];
  LoggingOperation *c = [LoggingOperation new];
  LoggingOperation *d = [LoggingOperation new];
  a->tag = 1;
  b->tag = 2;
  c->tag = 3;
  d->tag = 4;
  [b addDependency:c];
  [d cancel];
  [queue addOperation:a];
  [queue addOperation:b];
  [queue addOperation:c];
  [queue addOperation:d];
  [queue waitUntilAllOperationsAreFinished];
  if (operation_log_count != 3)
    return -1;
  int b_index = -1, c_index = -1;
  for (int i = 0; i < 3; i++) {
    if (operation_log[i] == 2)
      b_index = i;
    if (operation_log[i] == 3)
      c_index = i;
  }
  if (c_index < 0 || b_index < c_index)
    return -2;
  if (![d isFinished] || ![d isCancelled] || [queue operationCount] != 0)
    return -3;
  if (![a isFinished] || [a isExecuting] || [a isConcurrent])
    return -4;

  // A concurrent operation, finishing on its own thread.
  operation_log_count = 0;
  ConcurrentOperation *e = [ConcurrentOperation new];
  [queue addOperation:e];
  [queue waitUntilAllOperationsAreFinished];
  if (operation_log_count != 1 || operation_log[0] != 9 || ![e isFinished])
    return -5;

  // NSInvocationOperation, without and with an object.
  operation_log_count = 0;
  InvocationOperationTarget *target = [InvocationOperationTarget new];
  NSInvocationOperation *f =
      [[NSInvocationOperation alloc] initWithTarget:target
                                           selector:@selector(log:)
                                             object:nil];
  NSInvocationOperation *g =
      [[NSInvocationOperation alloc] initWithTarget:target
                                           selector:@selector(log:)
                                             object:target];
  [queue addOperation:f];
  [queue addOperation:g];
  [queue waitUntilAllOperationsAreFinished];
  if (operation_log_count != 2 || operation_log[0] + operation_log[1] != 15)
    return -6;

  [a release];
  [b release];
  [c release];
  [d release];
  [e release];
  [f release];
  [g release];
  [target release];
  [queue release];
  return 0;
}

@interface NSThreadExitTarget : NSObject {
@public
  volatile int reached_exit;
  volatile int ran_after_exit;
}
- (void)run:(id)unused;
@end

@implementation NSThreadExitTarget
- (void)run:(id)unused {
  reached_exit = 1;
  [NSThread exit];
  ran_after_exit = 1;
}
@end

void *pthread_exit_thread(void *arg) {
  *(int *)arg = 1;
  pthread_exit((void *)42);
  *(int *)arg = 2;
  return NULL;
}

int test_NSThread_exit_pthread_exit() {
  NSThreadExitTarget *target = [NSThreadExitTarget new];
  NSThread *thread = [[NSThread alloc] initWithTarget:target
                                             selector:@selector(run:)
                                               object:nil];
  [thread start];
  for (int i = 0; i < 5000 && ![thread isFinished]; i++)
    usleep(1000);
  if (!target->reached_exit || target->ran_after_exit)
    return -1;
  if ([thread isExecuting] || ![thread isFinished])
    return -2;
  [thread release];
  [target release];

  int progress = 0;
  void *ret = NULL;
  pthread_t p;
  if (pthread_create(&p, NULL, pthread_exit_thread, &progress) != 0)
    return -3;
  if (pthread_join(p, &ret) != 0)
    return -4;
  if (progress != 1 || ret != (void *)42)
    return -5;

  return 0;
}

int second_thread_thread_size_res = -1;

void *second_thread(void *arg) {
  size_t stack_size = pthread_get_stacksize_np(pthread_self());
  if (stack_size == 512 * 1024) {
    second_thread_thread_size_res = 0;
  }
  return NULL;
}

int test_pthread_get_stacksize_np() {
  size_t stack_size = pthread_get_stacksize_np(pthread_self());
  if (stack_size != 1024 * 1024 - getpagesize()) {
    return -1;
  }

  pthread_t p;
  if (pthread_create(&p, NULL, second_thread, NULL) != 0)
    return -2;
  if (pthread_join(p, NULL) != 0)
    return -3;
  if (second_thread_thread_size_res != 0)
    return -4;

  return 0;
}

int test_strncpy() {
  char *src = "test\0abcd";
  char dst[10];
  char *retval;

  char expected1[] = "test\x00\x7F\x7F\x7F\x7F\x7F";
  memset(dst, 0x7F, 10);
  retval = strncpy(dst, src, 5);
  if (retval != dst || memcmp(retval, expected1, 10))
    return 1;

  char expected2[] = "te\x7F\x7F\x7F\x7F\x7F\x7F\x7F\x7F";
  memset(dst, 0x7F, 10);
  retval = strncpy(dst, src, 2);
  if (retval != dst || memcmp(retval, expected2, 10))
    return 2;

  char expected3[] = "test\x00\x00\x00\x00\x00\x00";
  memset(dst, 0x7F, 10);
  retval = strncpy(dst, src, 10);
  if (retval != dst || memcmp(retval, expected3, 10))
    return 3;

  return 0;
}

int test_strncat() {
  {
    char uno[] = "uno\0zzzz";
    char dos[] = "dos\0ZZZZ";

    char expected[] = "unodos\0z";
    char *new = strncat(uno, dos, 100);
    if (new != uno || memcmp(new, expected, 8))
      return 1;
  }

  {
    char uno[] = "uno\0zzzz";
    char dos[] = "dos\0ZZZZ";

    char expected[] = "unod\0zzz";
    char *new = strncat(uno, dos, 1);
    if (new != uno || memcmp(new, expected, 8))
      return 2;
  }

  {
    char uno[] = "uno\0zzzz";
    char dos[] = "dosZZZZZ";

    char expected[] = "unodos\0z";
    char *new = strncat(uno, dos, 3);
    if (new != uno || memcmp(new, expected, 8))
      return 3;
  }

  return 0;
}

int test_strlcpy() {
  {
    char src[7] = "origen";
    char dst[15] = "destinodestino";
    char expected[] = "or\0tinodestino";
    int ret = strlcpy(dst, src, 3);
    if (ret != 6 || memcmp(dst, expected, 15)) {
      printf("%d %s\t", ret, dst);
      return 1;
    }
  }

  {
    char src[7] = "origen";
    char dst[15] = "destinodestino";
    char expected[] = "orige\0odestino";
    int ret = strlcpy(dst, src, 6);
    if (ret != 6 || memcmp(dst, expected, 15)) {
      printf("%d %s\t", ret, dst);
      return 2;
    }
  }

  {
    char src[7] = "origen";
    char dst[15] = "destinodestino";
    char expected[] = "origen\0destino";
    int ret = strlcpy(dst, src, 9);
    if (ret != 6 || memcmp(dst, expected, 15)) {
      printf("%d %s\t", ret, dst);
      return 3;
    }
  }

  return 0;
}

int test_setlocale() {
  char *locale;

  // Test getting default locale
  locale = setlocale(LC_ALL, NULL);
  if (strcmp(locale, "C") != 0) {
    return 1;
  }

  // Test setting a locale category
  locale = setlocale(LC_NUMERIC, "POSIX");
  if (strcmp(locale, "POSIX") != 0) {
    return 2;
  }

  // Test if other categories are unaffected
  locale = setlocale(LC_TIME, NULL);
  if (strcmp(locale, "C") != 0) {
    return 3;
  }

  // Set C locale back for numeric
  locale = setlocale(LC_NUMERIC, "C");
  if (strcmp(locale, "C") != 0) {
    return 4;
  }

  return 0;
}

const int PATH_BUF_SIZE = 256;
// static array for path: not great, not terrible
char path[PATH_BUF_SIZE];

const char *path_test_app() {
#ifdef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // assume project dir as cwd
  return "./tests/TestApp.app";
#else
  bzero(path, PATH_BUF_SIZE);
  CFBundleRef mainBundle = CFBundleGetMainBundle();
  CFURLRef bundleURL = CFBundleCopyBundleURL(mainBundle);
  CFURLGetFileSystemRepresentation(bundleURL,
                                   true, // Resolve against base (absolute path)
                                   (UInt8 *)path, // Output buffer
                                   PATH_BUF_SIZE  // Buffer size
  );
  CFRelease(bundleURL);
  return path;
#endif
}

int test_dirent() {
  struct dirent *dp;
  DIR *dirp = opendir(path_test_app());
  if (dirp == NULL) {
    return -1;
  }
  char *contents[] = {"TestApp", "Info.plist", "PkgInfo"};
  int counts[] = {1, 1, 1};
  int total = sizeof(contents) / sizeof(char *);
  while ((dp = readdir(dirp)) != NULL) {
    for (int i = 0; i < total; i++) {
      if (strcmp(contents[i], dp->d_name) == 0) {
        counts[i]--;
        break;
      }
    }
  }
  closedir(dirp);
  for (int i = 0; i < total; i++) {
    if (counts[i] != 0) {
      return -2;
    }
  }
  return 0;
}

int test_scandir() {
  struct dirent **namelist;
  int n = scandir(path_test_app(), &namelist, NULL, NULL);
  if (n < 0) {
    return -1;
  }
  char *contents[] = {"TestApp", "Info.plist", "PkgInfo"};
  int counts[] = {1, 1, 1};
  int total = sizeof(contents) / sizeof(char *);
  while (n--) {
    for (int i = 0; i < total; i++) {
      if (strcmp(contents[i], namelist[n]->d_name) == 0) {
        counts[i]--;
        break;
      }
    }
    free(namelist[n]);
  }
  free(namelist);
  for (int i = 0; i < total; i++) {
    if (counts[i] != 0) {
      return -2;
    }
  }
  return 0;
}

int test_read_directory_as_fd() {
  FILE *dir_stream = fopen(path_test_app(), "r");
  if (dir_stream == NULL) {
    return -1;
  }
  char buffer[1024];
  size_t bytes_read = fread(buffer, 1, 4, dir_stream);
  if (bytes_read != 0) {
    return -2;
  }
  if (errno != EISDIR) {
    return -3;
  }
  fclose(dir_stream);
  return 0;
}

int test_glob() {
  glob_t gstruct;
  char buffer[256];
  bzero(buffer, 256);
  strcpy(buffer, path_test_app());
  strcat(buffer, "/*.plist");
  int res = glob(buffer, GLOB_NOSORT | GLOB_NOESCAPE, NULL, &gstruct);
  if (res != 0) {
    return -1;
  }
  char *expected = "Info.plist";
  char *found = *gstruct.gl_pathv;
  size_t found_len = strlen(found);
  size_t expected_len = strlen(expected);
  if (memcmp(found + (found_len - expected_len), expected, expected_len) != 0) {
    return -2;
  }
  globfree(&gstruct);
  bzero(buffer, 256);
  strcpy(buffer, path_test_app());
  strcat(buffer, "/*.abcdef");
  res = glob(buffer, GLOB_NOSORT | GLOB_NOESCAPE, NULL, &gstruct);
  if (res == 0) {
    return -3;
  }
  globfree(&gstruct);
  return 0;
}

int test_fnmatch() {
  // Literal match
  if (fnmatch("hello", "hello", 0) != 0)
    return -1;
  if (fnmatch("hello", "world", 0) != FNM_NOMATCH)
    return -2;

  // `*` wildcard
  if (fnmatch("*", "anything", 0) != 0)
    return -3;
  if (fnmatch("*", "", 0) != 0)
    return -4;
  if (fnmatch("hello*", "hello world", 0) != 0)
    return -5;
  if (fnmatch("*world", "hello world", 0) != 0)
    return -6;
  if (fnmatch("hel*lo", "hello", 0) != 0)
    return -7;
  if (fnmatch("hel*lo", "helxxxlo", 0) != 0)
    return -8;
  if (fnmatch("*.txt", "file.txt", 0) != 0)
    return -9;
  if (fnmatch("*.txt", "file.md", 0) != FNM_NOMATCH)
    return -10;
  return 0;
}

int test_strchr() {
  char *src = "abc";
  if (strchr(src, 'a')[0] != 'a' || strrchr(src, 'a')[0] != 'a')
    return -1;
  if (strchr(src, 'b')[0] != 'b' || strrchr(src, 'b')[0] != 'b')
    return -2;
  if (strchr(src, 'c')[0] != 'c' || strrchr(src, 'c')[0] != 'c')
    return -3;
  if (strchr(src, '\0')[0] != '\0' || strrchr(src, '\0')[0] != '\0')
    return -4;
  if (strchr(src, 'd') != NULL || strrchr(src, 'd') != NULL)
    return -5;
  return 0;
}

int test_swprintf() {
  wchar_t wcsbuf[20];
  int res = swprintf(wcsbuf, 20, L"%s", "abc");
  if (res != 3)
    return -1;
  res = swprintf(wcsbuf, 2, L"%d", 510);
  if (res != -1)
    return -2;
  res = swprintf(wcsbuf, 20, L"%S", L"abc");
  if (res != 3)
    return -3;
  return 0;
}

int test_realpath() {
  char buf[256];
  if (chdir(path_test_app()))
    return -1;
  // absolute path
  char *res = realpath("/usr", buf);
  if (!res || strcmp(res, "/usr") != 0)
    return -2;
  // relative path
  res = realpath("TestApp", buf);
  char *cwd = getcwd(NULL, 0);
  if (!res || strncmp(cwd, res, strlen(cwd)) != 0 ||
      strncmp("/TestApp", res + strlen(cwd), 8) != 0)
    return -3;
  // `..` and `.` resolution
  res = realpath("../TestApp.app/./TestApp", buf);
  if (!res || strncmp(cwd, res, strlen(cwd)) != 0 ||
      strncmp("/TestApp", res + strlen(cwd), 8) != 0)
    return -4;
  return 0;
}

int test_ungetc() {
  FILE *file = fopen("test_ungetc", "r");
  if (file == NULL) {
    return -1;
  }
  char c = getc(file);
  if (c != 'a') {
    fclose(file);
    return -2;
  }
  // ungetc with _wrong_ char
  c = ungetc('b', file);
  if (c != 'b') {
    fclose(file);
    return -3;
  }
  char buf[4];
  memset(buf, '\0', 4);
  size_t read = fread(buf, 1, 3, file);
  fclose(file);
  if (read != 3) {
    return -4;
  }
  // The pushed back byte replaces the 'a', it isn't read twice.
  if (strcmp(buf, "bbc") != 0) {
    return -5;
  }
  return 0;
}

int test_fread_after_fclose() {
  FILE *file = fopen("test_ungetc", "r");
  if (file == NULL) {
    return -1;
  }
  fclose(file);
  // Undefined, but on iPhone OS the FILE stays allocated and reads fail.
  char buf[4];
  if (fread(buf, 1, 3, file) != 0) {
    return -2;
  }
  FILE *file2 = fopen("test_ungetc", "r");
  if (file2 == NULL) {
    return -3;
  }
  size_t read = fread(buf, 1, 3, file2);
  fclose(file2);
  if (read != 3 || buf[0] != 'a') {
    return -4;
  }
  return 0;
}

int test_fscanf() {
  char str[256];
  int a;
  float f;
  FILE *file = fopen("test_fscanf", "r");
  if (file == NULL) {
    return -1;
  }
  int matched = fscanf(file, "%s", str);
  if (!(matched == 1 && strcmp(str, "no_spaces_line") == 0)) {
    return -2;
  }
  matched = fscanf(file, "%s %d", str, &a);
  if (!(matched == 2 && strcmp(str, "one") == 0 && a == -100)) {
    return -3;
  }
  matched = fscanf(file, "%s", str);
  if (!(matched == 1 && strcmp(str, "string") == 0)) {
    return -4;
  }
  matched = fscanf(file, "%f", &f);
  if (!(matched == 1 && fabs(f - 3.14) < 0.001)) {
    return -5;
  }
  matched = fscanf(file, "%s", str);
  if (matched != -1) { // EOF
    return -6;
  }
  fclose(file);
  return 0;
}

// Below tests are on par with test_sscanf(),
// but reading data from a file instead.
// Please update those as well if you add new
// test cases to test_sscanf()
int test_fscanf_new() {
  FILE *file = fopen("test_fscanf_new", "r");
  if (!file)
    return -1;

#define SKIP_LINE(f)                                                           \
  do {                                                                         \
    int ch;                                                                    \
    while ((ch = fgetc(f)) != '\n' && ch != -1)                                \
      ;                                                                        \
  } while (0)

  int a, b, matched;
  short c, d;
  float f, f1, f2, f3, f4, f5, f6;
  double lf;
  char str[256], str1[4];

  matched = fscanf(file, "%d.%d", &a, &b);
  if (!(matched == 2 && a == 1 && b == 23))
    return -2;
  SKIP_LINE(file);

  matched = fscanf(file, "abc%d.%d", &a, &b);
  if (!(matched == 2 && a == 111 && b == 42))
    return -3;
  SKIP_LINE(file);

  matched = fscanf(file, "%d.%d", &a, &b);
  if (matched != 0)
    return -4;
  SKIP_LINE(file);

  matched = fscanf(file, "%[^,],%d", str, &b);
  if (!(matched == 2 && strcmp(str, "abc") == 0 && b == 8))
    return -5;
  SKIP_LINE(file);

  matched = fscanf(file, "%hi,%i", &c, &a);
  if (!(matched == 2 && c == 9 && a == 10))
    return -6;
  SKIP_LINE(file);

  matched = fscanf(file, "%d", &a);
  if (matched != 0)
    return -7;
  SKIP_LINE(file);

  matched = fscanf(file, "%d %d", &a, &b);
  if (!(matched == 2 && a == 10 && b == -10))
    return -8;
  SKIP_LINE(file);

  matched = fscanf(file, "%hd %hd", &c, &d);
  if (!(matched == 2 && c == 10 && d == -10))
    return -9;
  SKIP_LINE(file);

  matched = fscanf(file, "%d %d", &a, &b);
  if (!(matched == 1 && a == 3000))
    return -10;
  SKIP_LINE(file);

  matched = fscanf(file, "%08x", &a);
  if (!(matched == 1 && a == 16711680))
    return -11;
  SKIP_LINE(file);

  matched = fscanf(file, "%s %f", str, &f);
  if (!(matched == 2 && strcmp(str, "ABC") == 0 && f == 1.0f))
    return -12;
  SKIP_LINE(file);

  matched = fscanf(file, "%s\t%f", str, &f);
  if (!(matched == 2 && strcmp(str, "ABC") == 0 && f == 1.0f))
    return -13;
  SKIP_LINE(file);

  matched = fscanf(file, "%s %f", str, &f);
  if (!(matched == 2 && strcmp(str, "MAX") == 0 && f == 48.0f))
    return -14;
  SKIP_LINE(file);

  matched = fscanf(file, "%i", &a);
  if (!(matched == 1 && a == 9))
    return -15;
  SKIP_LINE(file);

  matched = fscanf(file, "%i", &a);
  if (!(matched == 1 && a == 0))
    return -16;
  SKIP_LINE(file);

  matched = fscanf(file, "%2x%2x", &a, &b);
  if (!(matched == 2 && a == 0xFF && b == 0x00))
    return -17;
  SKIP_LINE(file);

  matched = fscanf(file, "%10x", &a);
  if (!(matched == 1 && a == 0xAA))
    return -18;
  SKIP_LINE(file);

  matched = fscanf(file, "%lf", &lf);
  if (!(matched == 1 && lf == 3.14159265359))
    return -19;
  SKIP_LINE(file);

  matched = fscanf(file, "%[a-z]", str);
  if (!(matched == 1 && strcmp(str, "hello") == 0))
    return -20;
  SKIP_LINE(file);

  matched = fscanf(file, "%[^0-9]", str);
  if (!(matched == 1 && strcmp(str, "abc") == 0))
    return -21;
  SKIP_LINE(file);

  matched = fscanf(file, "%[-0-9]", str);
  if (!(matched == 1 && strcmp(str, "-123") == 0))
    return -22;
  SKIP_LINE(file);

  matched = fscanf(file, "%[a-z-]", str);
  if (!(matched == 1 && strcmp(str, "a-b") == 0))
    return -23;
  SKIP_LINE(file);

  matched = fscanf(file, "%[^0-9]", str);
  if (matched != 0)
    return -24;
  SKIP_LINE(file);

  matched = fscanf(file, "%[A-Za-z0-9_]", str);
  if (!(matched == 1 && strcmp(str, "Var_123") == 0))
    return -25;
  SKIP_LINE(file);

  matched = fscanf(file, "%s", str);
  if (!(matched == 1 && strcmp(str, "NAME") == 0))
    return -26;
  SKIP_LINE(file);

  matched = fscanf(file, "%s", str);
  if (!(matched == 1 && strcmp(str, "NAME") == 0))
    return -27;
  SKIP_LINE(file);

  matched = fscanf(file, "%s %s", str, str1);
  if (!(matched == 2 && strcmp(str, "A") == 0 && strcmp(str1, "B") == 0))
    return -28;
  SKIP_LINE(file);

  matched = fscanf(file, " numJoints %d", &a);
  if (!(matched == 1 && a == 110))
    return -29;
  SKIP_LINE(file);

  matched = fscanf(file, " %s %d ( %f %f %f ) ( %f %f %f )", str, &a, &f1, &f2,
                   &f3, &f4, &f5, &f6);
  if (!(matched == 8 && strcmp(str, "\"origin\"") == 0 && a == -1 &&
        f1 == 0.0f && fabs(f4 + 0.7071067095f) < 1e-10f && f6 == 0.0f))
    return -30;
  SKIP_LINE(file);

  // '%g' test cases
  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && f == 123.0f))
    return -31;
  SKIP_LINE(file);

  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && fabs(f - 1.23f) < 1e-5f))
    return -32;
  SKIP_LINE(file);

  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && fabs(f - 1.23e-4f) < 1e-8f))
    return -33;
  SKIP_LINE(file);

  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && fabs(f - 12300.0f) < 1e-5f))
    return -34;
  SKIP_LINE(file);

  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && fabs(f - 1.23f) < 1e-5f))
    return -35;
  SKIP_LINE(file);

  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && fabs(f - -1.23f) < 1e-5f))
    return -36;
  SKIP_LINE(file);

  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && fabs(f - 0.5f) < 1e-5f))
    return -37;
  SKIP_LINE(file);

  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && fabs(f - -0.5f) < 1e-5f))
    return -38;
  SKIP_LINE(file);

  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && fabs(f - 100000.0f) < 1e-5f))
    return -39;
  SKIP_LINE(file);

  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && fabs(f - 100000.0f) < 1e-5f))
    return -40;
  SKIP_LINE(file);

  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && fabs(f - 1.23f) < 1e-5f))
    return -41;
  SKIP_LINE(file);

  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && fabs(f - 12300.0f) < 1e-5f))
    return -42;
  SKIP_LINE(file);

  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && fabs(f - -0.000123f) < 1e-8f))
    return -43;
  SKIP_LINE(file);

  matched = fscanf(file, "%g", &f);
  if (!(matched == 1 && f == 123.0f))
    return -44;
  SKIP_LINE(file);

  // %hu (unsigned short) edge cases
  unsigned short us, us2;
  matched = fscanf(file, "%hu", &us);
  if (!(matched == 1 && us == 0))
    return -45;
  SKIP_LINE(file);

  matched = fscanf(file, "%hu", &us);
  if (!(matched == 1 && us == 65535))
    return -46;
  SKIP_LINE(file);

  // Truncation: 65536 wraps to 0 as unsigned short
  matched = fscanf(file, "%hu", &us);
  if (!(matched == 1 && us == 0))
    return -47;
  SKIP_LINE(file);

  // Truncation: 65537 wraps to 1 as unsigned short
  matched = fscanf(file, "%hu", &us);
  if (!(matched == 1 && us == 1))
    return -48;
  SKIP_LINE(file);

  matched = fscanf(file, "%hu %hu", &us, &us2);
  if (!(matched == 2 && us == 100 && us2 == 200))
    return -49;
  SKIP_LINE(file);

  // width limits the conversion
  matched = fscanf(file, "%3hu", &us);
  if (!(matched == 1 && us == 123))
    return -50;
  SKIP_LINE(file);

  // %hhu (unsigned char) edge cases
  unsigned char uc, uc2;
  matched = fscanf(file, "%hhu", &uc);
  if (!(matched == 1 && uc == 0))
    return -51;
  SKIP_LINE(file);

  matched = fscanf(file, "%hhu", &uc);
  if (!(matched == 1 && uc == 255))
    return -52;
  SKIP_LINE(file);

  // Truncation: 256 wraps to 0 as unsigned char
  matched = fscanf(file, "%hhu", &uc);
  if (!(matched == 1 && uc == 0))
    return -53;
  SKIP_LINE(file);

  // Truncation: 257 wraps to 1 as unsigned char
  matched = fscanf(file, "%hhu", &uc);
  if (!(matched == 1 && uc == 1))
    return -54;
  SKIP_LINE(file);

  matched = fscanf(file, "%hhu %hhu", &uc, &uc2);
  if (!(matched == 2 && uc == 10 && uc2 == 20))
    return -55;
  SKIP_LINE(file);

  // width limits the conversion
  matched = fscanf(file, "%2hhu", &uc);
  if (!(matched == 1 && uc == 12))
    return -56;
  SKIP_LINE(file);

  // Overflow above UINT_MAX: per C semantics, the input is parsed as
  // a wide unsigned and only the low bits are stored, so 0x100000000
  // gives 0 in both u16 and u8.
  matched = fscanf(file, "%hu", &us);
  if (!(matched == 1 && us == 0))
    return -57;
  SKIP_LINE(file);

  matched = fscanf(file, "%hhu", &uc);
  if (!(matched == 1 && uc == 0))
    return -58;
  SKIP_LINE(file);

  // %hx (unsigned short, hex) truncation
  matched = fscanf(file, "%hx", &us);
  if (!(matched == 1 && us == 0xFFFF))
    return -59;
  SKIP_LINE(file);

  // Truncation: 0x10000 wraps to 0 as unsigned short
  matched = fscanf(file, "%hx", &us);
  if (!(matched == 1 && us == 0))
    return -60;
  SKIP_LINE(file);

  // Truncation: 0x10001 wraps to 1 as unsigned short
  matched = fscanf(file, "%hx", &us);
  if (!(matched == 1 && us == 1))
    return -61;
  SKIP_LINE(file);

  // %hhx (unsigned char, hex) truncation
  matched = fscanf(file, "%hhx", &uc);
  if (!(matched == 1 && uc == 0xFF))
    return -62;
  SKIP_LINE(file);

  // Truncation: 0x100 wraps to 0 as unsigned char
  matched = fscanf(file, "%hhx", &uc);
  if (!(matched == 1 && uc == 0))
    return -63;
  SKIP_LINE(file);

  // Truncation: 0x101 wraps to 1 as unsigned char
  matched = fscanf(file, "%hhx", &uc);
  if (!(matched == 1 && uc == 1))
    return -64;
  SKIP_LINE(file);

  // %hd (signed short) edge cases
  short ss, ss2;
  matched = fscanf(file, "%hd", &ss);
  if (!(matched == 1 && ss == 0))
    return -65;
  SKIP_LINE(file);

  matched = fscanf(file, "%hd", &ss);
  if (!(matched == 1 && ss == 32767))
    return -66;
  SKIP_LINE(file);

  matched = fscanf(file, "%hd", &ss);
  if (!(matched == 1 && ss == -32768))
    return -67;
  SKIP_LINE(file);

  // Truncation: 32768 wraps to -32768 as signed short
  matched = fscanf(file, "%hd", &ss);
  if (!(matched == 1 && ss == -32768))
    return -68;
  SKIP_LINE(file);

  // Truncation: -32769 wraps to 32767 as signed short
  matched = fscanf(file, "%hd", &ss);
  if (!(matched == 1 && ss == 32767))
    return -69;
  SKIP_LINE(file);

  matched = fscanf(file, "%hd %hd", &ss, &ss2);
  if (!(matched == 2 && ss == -100 && ss2 == 200))
    return -70;
  SKIP_LINE(file);

  // width limits the conversion
  matched = fscanf(file, "%3hd", &ss);
  if (!(matched == 1 && ss == 123))
    return -71;
  SKIP_LINE(file);

  // width counts the sign character
  matched = fscanf(file, "%4hd", &ss);
  if (!(matched == 1 && ss == -123))
    return -72;
  SKIP_LINE(file);

  // %hhd (signed char) edge cases
  signed char sc, sc2;
  matched = fscanf(file, "%hhd", &sc);
  if (!(matched == 1 && sc == 0))
    return -73;
  SKIP_LINE(file);

  matched = fscanf(file, "%hhd", &sc);
  if (!(matched == 1 && sc == 127))
    return -74;
  SKIP_LINE(file);

  matched = fscanf(file, "%hhd", &sc);
  if (!(matched == 1 && sc == -128))
    return -75;
  SKIP_LINE(file);

  // Truncation: 128 wraps to -128 as signed char
  matched = fscanf(file, "%hhd", &sc);
  if (!(matched == 1 && sc == -128))
    return -76;
  SKIP_LINE(file);

  // Truncation: -129 wraps to 127 as signed char
  matched = fscanf(file, "%hhd", &sc);
  if (!(matched == 1 && sc == 127))
    return -77;
  SKIP_LINE(file);

  matched = fscanf(file, "%hhd %hhd", &sc, &sc2);
  if (!(matched == 2 && sc == -10 && sc2 == 20))
    return -78;
  SKIP_LINE(file);

  // width limits the conversion
  matched = fscanf(file, "%2hhd", &sc);
  if (!(matched == 1 && sc == 12))
    return -79;
  SKIP_LINE(file);

  // width counts the sign character
  matched = fscanf(file, "%3hhd", &sc);
  if (!(matched == 1 && sc == -12))
    return -80;
  SKIP_LINE(file);

  // max_width for %s specifier
  // width truncates a longer token
  matched = fscanf(file, "%3s", str);
  if (!(matched == 1 && strcmp(str, "abc") == 0))
    return -81;
  SKIP_LINE(file);

  // width larger than the token reads the whole token
  matched = fscanf(file, "%5s", str);
  if (!(matched == 1 && strcmp(str, "ab") == 0))
    return -82;
  SKIP_LINE(file);

  // width of 1
  matched = fscanf(file, "%1s", str);
  if (!(matched == 1 && strcmp(str, "a") == 0))
    return -83;
  SKIP_LINE(file);

  // input length exactly equals width
  matched = fscanf(file, "%3s", str);
  if (!(matched == 1 && strcmp(str, "abc") == 0))
    return -84;
  SKIP_LINE(file);

  // %s stopped by whitespace before width is reached
  matched = fscanf(file, "%5s", str);
  if (!(matched == 1 && strcmp(str, "ab") == 0))
    return -85;
  SKIP_LINE(file);

  // leading whitespace is skipped and does not count towards width
  matched = fscanf(file, "%3s", str);
  if (!(matched == 1 && strcmp(str, "abc") == 0))
    return -86;
  SKIP_LINE(file);

  // width limits %s leaving remainder for next conversion
  matched = fscanf(file, "%3s%s", str, str1);
  if (!(matched == 2 && strcmp(str, "abc") == 0 && strcmp(str1, "def") == 0))
    return -87;
  SKIP_LINE(file);

  // two width-limited %s split a single token
  matched = fscanf(file, "%3s%3s", str, str1);
  if (!(matched == 2 && strcmp(str, "abc") == 0 && strcmp(str1, "def") == 0))
    return -88;
  SKIP_LINE(file);

  // width-truncated %s leaves the remainder for a following %d
  matched = fscanf(file, "%3s%d", str, &a);
  if (!(matched == 2 && strcmp(str, "abc") == 0 && a == 123))
    return -89;
  SKIP_LINE(file);

  fclose(file);
  return 0;
}

int test_fscanf_eof_before_match() {
  FILE *file = fopen("test_fscanf_eof_before_match", "r");
  if (!file)
    return -2;

  int a;
  int matched = fscanf(file, "%d", &a);
  fclose(file);

  if (matched != EOF)
    return -3;

  return 0;
}

int test_fscanf_eof_during_match() {
  FILE *file = fopen("test_fscanf_eof_during_match", "r");
  if (!file)
    return -2;

  int a, b;
  // This should match 123 into a, then hit EOF when trying to match the space
  // or the second %d
  int matched = fscanf(file, "%d %d", &a, &b);
  fclose(file);

  if (matched != 1 || a != 123)
    return -3;

  return 0;
}

int test_fscanf_match_then_eof() {
  FILE *file = fopen("test_fscanf_match_then_eof", "r");
  if (!file)
    return -2;

  int a;
  // This matched 123, then matches the space, then hits EOF.
  // Previously it would panic at the space because it tried to consume
  // all whitespace and hit EOF.
  int matched = fscanf(file, "%d ", &a);
  fclose(file);

  if (matched != 1 || a != 123)
    return -3;

  return 0;
}

int test_CGImage_JPEG() {
  FILE *file = fopen("test_1x1_black_pixel.jpg", "r");
  if (file == NULL) {
    return -1;
  }
  char buf[720];
  memset(buf, '\0', 720);
  size_t read = fread(buf, 1, 720, file);
  fclose(file);
  if (read != 720) {
    return -2;
  }
  CFDataRef dataRef = CFDataCreate(NULL, buf, sizeof(buf));
  if (dataRef == NULL) {
    return -3;
  }
  CGDataProviderRef dataProvider = CGDataProviderCreateWithCFData(dataRef);
  if (dataRef == NULL) {
    return -4;
  }
  CGImageRef imageRef = CGImageCreateWithJPEGDataProvider(
      dataProvider, NULL, 1 /* true */, 0 /* kCGRenderingIntentDefault */);
  if (imageRef == NULL) {
    return -5;
  }
  size_t width = CGImageGetWidth(imageRef);
  size_t height = CGImageGetHeight(imageRef);
  if (!(width == 1 && height == 1)) {
    return -6;
  }
  CFDataRef rawData = CGDataProviderCopyData(CGImageGetDataProvider(imageRef));
  const unsigned char *bytes = CFDataGetBytePtr(rawData);
  // Check that pixel is indeed a RGB black one
  if (!(bytes[0] == 0 && bytes[1] == 0 && bytes[2] == 0)) {
    return -7;
  }
  CFRelease(rawData);
  CFRelease(imageRef);
  CFRelease(dataProvider);
  return 0;
}

int test_CFStringFind() {
  CFStringRef a =
      CFStringCreateWithCString(NULL, "/a/b/c/b", kCFStringEncodingASCII);
  CFStringRef b = CFStringCreateWithCString(NULL, "/b", kCFStringEncodingASCII);
  CFStringRef d = CFStringCreateWithCString(NULL, "/d", kCFStringEncodingASCII);
  // 0 for default options
  CFRange r = CFStringFind(a, b, 0);
  if (!(r.location == 2 && r.length == 2)) {
    return -1;
  }
  // 4 for kCFCompareBackwards
  r = CFStringFind(a, b, 4);
  if (!(r.location == 6 && r.length == 2)) {
    return -2;
  }
  // search string in itself
  r = CFStringFind(a, a, 0);
  if (!(r.location == 0 && r.length == 8)) {
    return -3;
  }
  // search string in itself, backwards
  r = CFStringFind(a, a, 4);
  if (!(r.location == 0 && r.length == 8)) {
    return -4;
  }
  // not found case
  r = CFStringFind(a, d, 0);
  if (!(r.location == -1 && r.length == 0)) {
    return -5;
  }
  // 1 for kCFCompareCaseInsensitive
  CFStringRef b2 = CFStringCreateWithCString(NULL, "/B", 0x0600);
  r = CFStringFind(a, b2, 1);
  if (!(r.location == 2 && r.length == 2)) {
    return -6;
  }
  return 0;
}

int test_CFStringCreateWithCharacters() {
  const UniChar chars[] = {'H', 'i', 0xE9};
  CFStringRef a = CFStringCreateWithCharacters(NULL, chars, 3);
  CFStringRef b =
      CFStringCreateWithCString(NULL, "Hi\xC3\xA9", kCFStringEncodingUTF8);
  if (CFStringGetLength(a) != 3 || CFStringCompare(a, b, 0) != 0) {
    return -1;
  }
  CFStringRef empty = CFStringCreateWithCharacters(NULL, NULL, 0);
  if (CFStringGetLength(empty) != 0) {
    return -2;
  }
  CFRelease(a);
  CFRelease(b);
  CFRelease(empty);
  return 0;
}

#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
static int render_callback_frames;

static OSStatus half_amplitude(void *ref_con, uint32_t *flags,
                               const AudioTimeStamp *time_stamp, uint32_t bus,
                               uint32_t frames, AudioBufferList *data) {
  int16_t *samples = data->mBuffers[0].mData;
  for (uint32_t i = 0; i < frames; i++)
    samples[i] = 16384;
  render_callback_frames += frames;
  return 0;
}

static AudioUnit new_unit(uint32_t type, uint32_t sub_type) {
  AudioComponentDescription desc = {type, sub_type, 'appl', 0, 0};
  AudioComponentInstance unit = NULL;
  AudioComponent component = AudioComponentFindNext(NULL, &desc);
  if (component)
    AudioComponentInstanceNew(component, &unit);
  return unit;
}

// A 3D mixer fed by a converter, as some games build by hand.
int test_AudioUnit_mixer() {
  AudioUnit mixer = new_unit('aumx', '3dem');
  AudioUnit converter = new_unit('aufc', 'conv');
  if (!mixer || !converter)
    return -1;
  uint32_t buses = 2;
  // Property 11: element count; 8: stream format; 23: render callback;
  // 1: connection. Scopes: 1 input, 2 output.
  AudioUnitSetProperty(mixer, 11, 1, 0, &buses, sizeof(buses));
  AudioStreamBasicDescription mono = {22050,
                                      kAudioFormatLinearPCM,
                                      kAudioFormatFlagIsSignedInteger |
                                          kAudioFormatFlagIsPacked,
                                      2,
                                      1,
                                      2,
                                      1,
                                      16,
                                      0};
  AudioUnitSetProperty(converter, 8, 1, 0, &mono, sizeof(mono));
  AudioStreamBasicDescription bus_format;
  uint32_t size = sizeof(bus_format);
  AudioUnitGetProperty(mixer, 8, 1, 1, &bus_format, &size);
  AudioUnitSetProperty(converter, 8, 2, 0, &bus_format, sizeof(bus_format));
  AURenderCallbackStruct callback = {half_amplitude, NULL};
  AudioUnitSetProperty(converter, 23, 1, 0, &callback, sizeof(callback));
  // Element 0, with the bus in the struct.
  AudioUnitConnection connection = {converter, 0, 1};
  AudioUnitSetProperty(mixer, 1, 1, 0, &connection, sizeof(connection));
  // 3: gain, in decibels; about half.
  AudioUnitSetParameter(mixer, 3, 1, 1, -6.0206f, 0);

  int16_t out[64 * 2];
  AudioBufferList list = {1, {{2, sizeof(out), out}}};
  render_callback_frames = 0;
  AudioUnitRender(mixer, NULL, NULL, 0, 64, &list);
  int res = 0;
  // 44.1 kHz from 22.05 kHz: half as many frames asked for.
  if (render_callback_frames != 32)
    res = -2;
  for (int i = 0; i < 64 * 2 && !res; i++) {
    if (out[i] < 8180 || out[i] > 8200)
      res = -3;
  }
  AudioUnitConnection none = {NULL, 0, 1};
  AudioUnitSetProperty(mixer, 1, 1, 0, &none, sizeof(none));
  AudioUnitRender(mixer, NULL, NULL, 0, 64, &list);
  if (!res && (out[0] != 0 || out[127] != 0))
    res = -4;
  AudioComponentInstanceDispose(converter);
  AudioComponentInstanceDispose(mixer);
  return res;
}
#endif

int test_OSAtomic_bits_and_spin_lock() {
  // Bit 0 is the top bit of the first byte.
  uint8_t bytes[2] = {0, 0};
  if (OSAtomicTestAndSetBarrier(9, bytes) || bytes[1] != 0x40)
    return -1;
  if (!OSAtomicTestAndClearBarrier(9, bytes) || bytes[1] != 0)
    return -2;
  volatile uint32_t value = 1;
  if (OSAtomicOr32Barrier(6, &value) != 7 || OSAtomicAnd32(3, &value) != 3)
    return -3;
  OSSpinLock lock = OS_SPINLOCK_INIT;
  if (!OSSpinLockTry(&lock) || OSSpinLockTry(&lock))
    return -4;
  OSSpinLockUnlock(&lock);
  OSSpinLockLock(&lock);
  if (OSSpinLockTry(&lock))
    return -5;
  OSSpinLockUnlock(&lock);
  return 0;
}

#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
int test_CFHostStartInfoResolution() {
  CFStringRef name =
      CFStringCreateWithCString(NULL, "example.com", kCFStringEncodingUTF8);
  CFHostRef host = CFHostCreateWithName(NULL, name);
  CFRelease(name);
  CFStreamError error = {0, 0};
  // 0 is kCFHostAddresses. Offline, this fails with EAI_NONAME (8).
  Boolean ok = CFHostStartInfoResolution(host, 0, &error);
  CFRelease(host);
  if (ok) {
    return -1;
  }
  if (error.domain != kCFStreamErrorDomainNetDB || error.domain != 12) {
    return -2;
  }
  return error.error == 8 ? 0 : -3;
}
#endif

int test_CFStringGetBytes_wide() {
  // "Hi" and e acute, as UTF-8.
  CFStringRef str =
      CFStringCreateWithCString(NULL, "Hi\xC3\xA9", kCFStringEncodingUTF8);
  unsigned int buf32[4] = {9, 9, 9, 9};
  CFIndex used = 0;
  CFIndex res =
      CFStringGetBytes(str, CFRangeMake(0, 3), kCFStringEncodingUTF32LE, 0,
                       false, (UInt8 *)buf32, sizeof(buf32), &used);
  if (res != 3 || used != 12 || buf32[0] != 'H' || buf32[1] != 'i' ||
      buf32[2] != 0xE9 || buf32[3] != 9) {
    CFRelease(str);
    return -1;
  }
  unsigned short buf16[3] = {0};
  res = CFStringGetBytes(str, CFRangeMake(1, 2), kCFStringEncodingUTF16BE, 0,
                         false, (UInt8 *)buf16, sizeof(buf16), &used);
  CFRelease(str);
  if (res != 2 || used != 4 || buf16[0] != 0x6900 || buf16[1] != 0xE900)
    return -2;
  return 0;
}

// Not in the iPhone SDK's headers, but iPhone OS has it.
@interface NSDate (CalendarFormat)
- (NSString *)descriptionWithCalendarFormat:(NSString *)format
                                   timeZone:(NSTimeZone *)zone
                                     locale:(id)locale;
@end

int test_NSDate_descriptionWithCalendarFormat() {
  // 2009-07-04 13:05:09.250 UTC, a Saturday.
  NSDate *date = [NSDate dateWithTimeIntervalSince1970:1246712709.25];
  NSTimeZone *zone = [NSTimeZone timeZoneForSecondsFromGMT:-3 * 3600 - 1800];
  NSString *format =
      [NSString stringWithUTF8String:"%a %A %b %B %d %e %j %m %y %Y %w|"
                                     "%H:%M:%S.%F %I %p %z|%x %X|%c|%%"];
  NSString *res = [date descriptionWithCalendarFormat:format
                                             timeZone:zone
                                               locale:nil];
#ifdef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // TODO: macOS's %x, %X and %c differ from ours. Check iPhone OS's.
  const char *expected = "Sat Saturday Jul July 04 4 185 07 09 2009 6|"
                         "09:35:09.250 09 AM -0330|Sat Jul 04 2009 09:35:09 "
                         "GMT-0330|Sat Jul 04 09:35:09 GMT-0330 2009|%";
#else
  const char *expected = "Sat Saturday Jul July 04 4 185 07 09 2009 6|"
                         "09:35:09.250 09 AM -0330|07/04/09 09:35:09|"
                         "09:35:09 07/04/09|%";
#endif
  if (![res isEqualToString:[NSString stringWithUTF8String:expected]]) {
    printf("%s\n", [res UTF8String]);
    return -1;
  }
  return 0;
}

int test_CFGetTypeID() {
  CFStringRef string =
      CFStringCreateWithCString(NULL, "a", kCFStringEncodingASCII);
  CFMutableStringRef mutable_string = CFStringCreateMutable(NULL, 0);
  int one = 1;
  CFNumberRef number = CFNumberCreate(NULL, kCFNumberIntType, &one);
  CFArrayRef array = CFArrayCreateMutable(NULL, 0, NULL);
  CFDictionaryRef dictionary =
      CFDictionaryCreate(NULL, NULL, NULL, 0, NULL, NULL);
  int res = 0;
  if (CFGetTypeID(string) != CFStringGetTypeID() ||
      CFGetTypeID(mutable_string) != CFStringGetTypeID())
    res = -1;
  else if (CFGetTypeID(number) != CFNumberGetTypeID())
    res = -2;
  else if (CFGetTypeID(array) != CFArrayGetTypeID())
    res = -3;
  else if (CFGetTypeID(dictionary) != CFDictionaryGetTypeID() ||
           CFDictionaryGetTypeID() == CFStringGetTypeID())
    res = -4;
  CFRelease(string);
  CFRelease(mutable_string);
  CFRelease(number);
  CFRelease(array);
  CFRelease(dictionary);
  return res;
}

int test_CFAbsoluteTimeGetGregorianDate() {
  // Before 2001 (and 1970), and past a 32-bit time_t.
  struct {
    CFAbsoluteTime at;
    SInt32 year;
    SInt8 month, day, hour, minute;
    double second;
  } cases[] = {
      {-992490140, 1969, 7, 20, 20, 17, 40},
      {1551675967.5, 2050, 3, 4, 5, 6, 7.5},
  };
  for (int i = 0; i < 2; i++) {
    CFGregorianDate date = CFAbsoluteTimeGetGregorianDate(cases[i].at, NULL);
    if (date.year != cases[i].year || date.month != cases[i].month ||
        date.day != cases[i].day || date.hour != cases[i].hour ||
        date.minute != cases[i].minute || date.second != cases[i].second)
      return -1 - i;
  }
  // A Sunday and a Friday, as 1 is Monday.
  if (CFAbsoluteTimeGetDayOfWeek(cases[0].at, NULL) != 7 ||
      CFAbsoluteTimeGetDayOfWeek(cases[1].at, NULL) != 5)
    return -3;
  return 0;
}

int test_mktime_range() {
  struct tm date = {0};
  date.tm_year = 2037 - 1900;
  date.tm_mon = 6;
  date.tm_mday = 1;
  if (mktime(&date) == -1)
    return -1;
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // A 32-bit time_t ends in 2038, as on iPhone OS (not 64-bit macOS).
  date.tm_year = 2050 - 1900;
  errno = 0;
  if (mktime(&date) != -1 || errno != EOVERFLOW)
    return -2;
#endif
  return 0;
}

int test_mktime_normalizes() {
  struct tm date = {0};
  date.tm_year = 2026 - 1900;
  date.tm_mday = 32; // January 32nd is February 1st, a Sunday.
  date.tm_hour = 12;
  time_t t = mktime(&date);
  if (t == -1)
    return -1;
  if (date.tm_mon != 1 || date.tm_mday != 1 || date.tm_wday != 0 ||
      date.tm_yday != 31)
    return -2;
  if (date.tm_gmtoff != localtime(&t)->tm_gmtoff)
    return -3;
  return 0;
}

int test_sbrk() {
  char *start = sbrk(0);
  if (start == (char *)-1)
    return -1;
  char *p = sbrk(100);
  if (p != start || sbrk(0) != start + 100)
    return -2;
  p[99] = 1;
  // Darwin's break never shrinks.
  if (sbrk(-50) != start + 100)
    return -3;
  errno = 0;
  if (sbrk(64 * 1024 * 1024) != (void *)-1 || errno != ENOMEM)
    return -4;
  if (sbrk(0) != start + 100)
    return -5;
  return 0;
}

int test_chmod_rmdir() {
  char dir[256], file[256];
  snprintf(dir, sizeof(dir), "%s/Documents/rmd",
           [NSHomeDirectory() UTF8String]);
  snprintf(file, sizeof(file), "%s/f", dir);
  rmdir(dir);
  if (mkdir(dir, 0755) != 0)
    return -1;
  if (chmod(dir, 0700) != 0)
    return -2;
  FILE *f = fopen(file, "w");
  if (!f)
    return -3;
  fclose(f);
  errno = 0;
  if (rmdir(dir) != -1 || errno != ENOTEMPTY)
    return -4;
  errno = 0;
  if (rmdir(file) != -1 || errno != ENOTDIR)
    return -5;
  if (unlink(file) != 0 || rmdir(dir) != 0)
    return -6;
  errno = 0;
  if (rmdir(dir) != -1 || errno != ENOENT)
    return -7;
  errno = 0;
  if (chmod(dir, 0700) != -1 || errno != ENOENT)
    return -8;
  return 0;
}

int test_strcspn() {
  size_t res = strcspn("abcdef", "abcd");
  if (res != 0) {
    return -1;
  }
  res = strcspn("abcdef", "ef");
  if (res != 4) {
    return -2;
  }
  res = strcspn("abcdef", "");
  if (res != 6) {
    return -3;
  }
  return 0;
}

int test_mbstowcs() {
  wchar_t wbuffer[64];
  char buffer[64];
  size_t res;

  char *test_str = "Hello, World!";
  res = mbstowcs(wbuffer, test_str, 64);
  if (res == (size_t)-1) {
    return -1;
  }

  res = wcstombs(buffer, wbuffer, 64);
  if (res == (size_t)-1) {
    return -2;
  }

  if (strcmp(test_str, buffer) != 0) {
    return -3;
  }

  return 0;
}

int test_CFMutableString() {
  CFMutableStringRef mut_str = CFStringCreateMutable(NULL, 0);
  CFStringRef fmt = CFStringCreateWithCString(NULL, "%d %.2f", 0x0600);
  CFStringAppendFormat(mut_str, NULL, fmt, -100, 3.14);
  CFStringRef res = CFStringCreateWithCString(NULL, "-100 3.14", 0x0600);
  if (CFStringCompare(mut_str, res, 0) != 0) {
    return -1;
  }
  return 0;
}

int test_fwrite() {
  FILE *some_file = fopen("TestApp", "r");
  size_t res = fwrite(NULL, 1, 1, some_file);
  fclose(some_file);
  if (res != 0) {
    return -1;
  }
  return 0;
}

// === flockfile / funlockfile tests ===

int test_flockfile_basic() {
  FILE *file = fopen("TestApp", "r");
  if (file == NULL)
    return -1;

  flockfile(file);
  funlockfile(file);

  fclose(file);
  return 0;
}

// flockfile is required to be recursive: the same thread may acquire the
// lock multiple times and must release it the same number of times.
int test_flockfile_recursive() {
  FILE *file = fopen("TestApp", "r");
  if (file == NULL)
    return -1;

  flockfile(file);
  flockfile(file);
  flockfile(file);
  funlockfile(file);
  funlockfile(file);
  funlockfile(file);

  // After unlocking the matching number of times, the stream must be
  // available again, so ftrylockfile must succeed.
  if (ftrylockfile(file) != 0) {
    fclose(file);
    return -2;
  }
  funlockfile(file);

  fclose(file);
  return 0;
}

int test_ftrylockfile_unlocked() {
  FILE *file = fopen("TestApp", "r");
  if (file == NULL)
    return -1;

  if (ftrylockfile(file) != 0) {
    fclose(file);
    return -2;
  }
  funlockfile(file);

  fclose(file);
  return 0;
}

struct ftrylockfile_args {
  FILE *file;
  int result;
};

void *ftrylockfile_other_thread(void *arg) {
  struct ftrylockfile_args *a = arg;
  a->result = ftrylockfile(a->file);
  // If we somehow obtained the lock (we shouldn't), release it so the
  // main thread is not left blocked.
  if (a->result == 0)
    funlockfile(a->file);
  return NULL;
}

// When a stream is locked by one thread, ftrylockfile from another thread
// must fail (return non-zero).
int test_ftrylockfile_locked_by_other_thread() {
  FILE *file = fopen("TestApp", "r");
  if (file == NULL)
    return -1;

  flockfile(file);

  struct ftrylockfile_args args = {file, -1};
  pthread_t p;
  if (pthread_create(&p, NULL, ftrylockfile_other_thread, &args) != 0) {
    funlockfile(file);
    fclose(file);
    return -2;
  }
  if (pthread_join(p, NULL) != 0) {
    funlockfile(file);
    fclose(file);
    return -3;
  }

  funlockfile(file);
  fclose(file);

  if (args.result == 0)
    return -4;
  return 0;
}

struct flockfile_blocking_args {
  FILE *file;
  pthread_mutex_t *mu;
  pthread_cond_t *cv;
  int *started;
  int *acquired;
};

void *flockfile_blocking_thread(void *arg) {
  struct flockfile_blocking_args *a = arg;

  // Announce that we are about to attempt flockfile, so the main thread
  // does not have to rely on a sleep to know we have made progress.
  pthread_mutex_lock(a->mu);
  *(a->started) = 1;
  pthread_cond_signal(a->cv);
  pthread_mutex_unlock(a->mu);

  // This call must block until the main thread releases the stream lock.
  flockfile(a->file);

  pthread_mutex_lock(a->mu);
  *(a->acquired) = 1;
  pthread_cond_signal(a->cv);
  pthread_mutex_unlock(a->mu);

  funlockfile(a->file);
  return NULL;
}

// flockfile must block another thread until the lock is released by the
// thread that currently owns it.
int test_flockfile_blocks_other_thread() {
  FILE *file = fopen("TestApp", "r");
  if (file == NULL)
    return -1;

  pthread_mutex_t mu;
  if (pthread_mutex_init(&mu, NULL) != 0) {
    fclose(file);
    return -2;
  }
  pthread_cond_t cv;
  if (pthread_cond_init(&cv, NULL) != 0) {
    pthread_mutex_destroy(&mu);
    fclose(file);
    return -3;
  }

  int started = 0;
  int acquired = 0;
  struct flockfile_blocking_args args = {file, &mu, &cv, &started, &acquired};

  flockfile(file);

  pthread_t p;
  if (pthread_create(&p, NULL, flockfile_blocking_thread, &args) != 0) {
    funlockfile(file);
    pthread_cond_destroy(&cv);
    pthread_mutex_destroy(&mu);
    fclose(file);
    return -4;
  }

  // Wait until the worker thread has reached the point right before
  // flockfile, then yield so the scheduler can run it into the blocking
  // call.
  pthread_mutex_lock(&mu);
  while (!started)
    pthread_cond_wait(&cv, &mu);
  pthread_mutex_unlock(&mu);
  sched_yield();

  pthread_mutex_lock(&mu);
  int acquired_before_unlock = acquired;
  pthread_mutex_unlock(&mu);

  funlockfile(file);

  // Once we have released the stream lock, the worker must eventually be
  // able to acquire it. Wait for that signal rather than for thread join
  // so that a hang in flockfile is attributed to this assertion.
  pthread_mutex_lock(&mu);
  while (!acquired)
    pthread_cond_wait(&cv, &mu);
  pthread_mutex_unlock(&mu);

  if (pthread_join(p, NULL) != 0) {
    pthread_cond_destroy(&cv);
    pthread_mutex_destroy(&mu);
    fclose(file);
    return -5;
  }

  pthread_cond_destroy(&cv);
  pthread_mutex_destroy(&mu);
  fclose(file);

  if (acquired_before_unlock != 0)
    return -6;
  if (acquired != 1)
    return -7;
  return 0;
}

// flockfile is most commonly used to make a sequence of stdio calls atomic
// from the perspective of other threads. Verify that the main stdio entry
// points work normally while the current thread holds the stream lock.
int test_flockfile_io_while_locked() {
  FILE *file = fopen("TestApp", "r");
  if (file == NULL)
    return -1;

  flockfile(file);

  // ftello must succeed and report the initial position.
  if (ftello(file) != 0) {
    funlockfile(file);
    fclose(file);
    return -2;
  }

  // fread must succeed and advance the position.
  char buf[8];
  size_t n = fread(buf, 1, sizeof(buf), file);
  if (n != sizeof(buf)) {
    funlockfile(file);
    fclose(file);
    return -3;
  }
  if (ftello(file) != (off_t)sizeof(buf)) {
    funlockfile(file);
    fclose(file);
    return -4;
  }

  // fseeko must succeed and reset the position.
  if (fseeko(file, 0, SEEK_SET) != 0) {
    funlockfile(file);
    fclose(file);
    return -5;
  }
  if (ftello(file) != 0) {
    funlockfile(file);
    fclose(file);
    return -6;
  }

  // feof / clearerr / fflush / fileno must not abort while the lock is
  // held by the calling thread.
  (void)feof(file);
  clearerr(file);
  (void)fflush(file);
  if (fileno(file) < 0) {
    funlockfile(file);
    fclose(file);
    return -7;
  }

  funlockfile(file);
  fclose(file);
  return 0;
}

// === end flockfile / funlockfile tests ===

int test_open() {
  int fd;
  // Test opening directories
  fd = open("/usr", O_RDONLY);
  if (fd == -1) {
    return -1;
  }
  close(fd);

  fd = open("/usr", O_WRONLY);
  if (fd != -1) {
    close(fd);
    return -2;
  }

  fd = open("/usr", O_RDWR);
  if (fd != -1) {
    close(fd);
    return -3;
  }

  return 0;
}

int test_close() {
  if (close(0) != 0)
    return -1;
  if (close(-1) == 0)
    return -2;
  if (close(1000) == 0)
    return -3;
  return 0;
}

// Counts the objects fast enumeration gives, as a for-in loop would.
static int count_by_fast_enumeration(id collection) {
  NSFastEnumerationState state = {0};
  id buffer[4];
  int total = 0;
  NSUInteger n;
  while ((n = [collection countByEnumeratingWithState:&state
                                              objects:buffer
                                                count:4]))
    total += n;
  return total;
}

// A subclass, as games make, with its own storage.
@interface CustomDictionary : NSDictionary {
  NSDictionary *_backing;
}
@end

@implementation CustomDictionary
- (instancetype)init {
  if ((self = [super init])) {
    NSString *key = [NSString stringWithUTF8String:"key"];
    NSString *value = [NSString stringWithUTF8String:"value"];
    _backing = [[NSDictionary
        dictionaryWithObjects:[NSArray arrayWithObjects:value, nil]
                      forKeys:[NSArray arrayWithObjects:key, nil]] retain];
  }
  return self;
}
- (NSUInteger)count {
  return [_backing count];
}
- (id)objectForKey:(id)key {
  return [_backing objectForKey:key];
}
- (id)keyEnumerator {
  return [_backing keyEnumerator];
}
- (void)dealloc {
  [_backing release];
  [super dealloc];
}
@end

int test_NSDictionary_subclass() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  CustomDictionary *dict = [[CustomDictionary alloc] init];
  NSString *key = [NSString stringWithUTF8String:"key"];
  NSString *value = [NSString stringWithUTF8String:"value"];
  int res = 0;
  if ([dict class] != [CustomDictionary class])
    res = -1;
  else if ([dict count] != 1 || ![[dict objectForKey:key] isEqual:value])
    res = -2;
  // Inherited methods use the subclass's own storage.
  else if (![[dict valueForKey:key] isEqual:value])
    res = -3;
  else if ([[dict allKeys] count] != 1 ||
           ![[[dict allValues] objectAtIndex:0] isEqual:value] ||
           ![[[dict objectEnumerator] nextObject] isEqual:value] ||
           count_by_fast_enumeration(dict) != 1 || [dict description] == nil)
    res = -4;
  [dict release];
  [pool drain];
  return res;
}

@interface CustomArray : NSArray {
  id _items[2];
}
@end

@implementation CustomArray
- (instancetype)init {
  if ((self = [super init])) {
    _items[0] = [[NSString stringWithUTF8String:"a"] retain];
    _items[1] = [[NSString stringWithUTF8String:"b"] retain];
  }
  return self;
}
- (NSUInteger)count {
  return 2;
}
- (id)objectAtIndex:(NSUInteger)index {
  return _items[index];
}
- (void)dealloc {
  [_items[0] release];
  [_items[1] release];
  [super dealloc];
}
@end

@interface CustomString : NSString
@end

@implementation CustomString
- (NSUInteger)length {
  return 5;
}
- (unsigned short)characterAtIndex:(NSUInteger)index {
  return "a,b,c"[index];
}
@end

@interface CustomSet : NSSet {
  NSArray *_items;
}
@end

@implementation CustomSet
- (instancetype)init {
  if ((self = [super init])) {
    _items = [[NSArray
        arrayWithObjects:[NSString stringWithUTF8String:"x"], nil] retain];
  }
  return self;
}
- (NSUInteger)count {
  return [_items count];
}
- (id)member:(id)object {
  return [_items containsObject:object] ? object : nil;
}
- (id)objectEnumerator {
  return [_items objectEnumerator];
}
- (void)dealloc {
  [_items release];
  [super dealloc];
}
@end

int test_NSSortDescriptor_selector() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSString *a = [NSString stringWithUTF8String:"a"];
  NSString *b = [NSString stringWithUTF8String:"b"];
  NSString *c = [NSString stringWithUTF8String:"C"];
  NSString *key = [NSString stringWithUTF8String:"self"];
  SEL sel = NSSelectorFromString(
      [NSString stringWithUTF8String:"caseInsensitiveCompare:"]);
  NSArray *array = [NSArray arrayWithObjects:b, a, c, nil];

  // compare: would put "C" first.
  NSSortDescriptor *descriptor = [NSSortDescriptor sortDescriptorWithKey:key
                                                               ascending:YES
                                                                selector:sel];
  NSArray *sorted = [array
      sortedArrayUsingDescriptors:[NSArray arrayWithObjects:descriptor, nil]];
  int res = 0;
  if ([descriptor selector] != sel ||
      ![sorted isEqualToArray:[NSArray arrayWithObjects:a, b, c, nil]])
    res = -1;

  // Descending, made with init.
  descriptor = [[NSSortDescriptor alloc] initWithKey:key
                                           ascending:NO
                                            selector:sel];
  sorted = [array
      sortedArrayUsingDescriptors:[NSArray arrayWithObjects:descriptor, nil]];
  if (res == 0 &&
      ![sorted isEqualToArray:[NSArray arrayWithObjects:c, b, a, nil]])
    res = -2;
  [descriptor release];
  [pool drain];
  return res;
}

int test_NSMutableSet_addObjectsFromArray() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSString *a = [NSString stringWithUTF8String:"a"];
  NSString *b = [NSString stringWithUTF8String:"b"];
  NSMutableSet *set = [NSMutableSet setWithCapacity:2];
  // A set holds each object only once.
  [set addObjectsFromArray:[NSArray arrayWithObjects:a, b, a, nil]];
  int res = [set count] == 2 && [set containsObject:a] && [set containsObject:b]
                ? 0
                : -1;
  [pool drain];
  return res;
}

// Subclasses, as games make, with their own storage. Inherited methods must
// work through their primitive methods.
int test_class_cluster_subclasses() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  int res = 0;

  CustomArray *array = [[CustomArray alloc] init];
  if ([array class] != [CustomArray class] || [array count] != 2 ||
      ![array containsObject:[NSString stringWithUTF8String:"b"]] ||
      count_by_fast_enumeration(array) != 2 ||
      ![[[array objectEnumerator] nextObject]
          isEqual:[NSString stringWithUTF8String:"a"]])
    res = -1;
  [array release];

  CustomString *string = [[CustomString alloc] init];
  NSString *plain = [NSString stringWithUTF8String:"a,b,c"];
  if (res == 0 &&
      ([string class] != [CustomString class] ||
       ![string isEqualToString:plain] || ![plain isEqualToString:string] ||
       [plain compare:string options:0] != NSOrderedSame ||
       strcmp([string UTF8String], "a,b,c") != 0 ||
       [[string componentsSeparatedByString:[NSString stringWithUTF8String:","]]
           count] != 3))
    res = -2;
  [string release];

  CustomSet *set = [[CustomSet alloc] init];
  if (res == 0 && ([set class] != [CustomSet class] || [set count] != 1 ||
                   ![set containsObject:[NSString stringWithUTF8String:"x"]] ||
                   [set containsObject:[NSString stringWithUTF8String:"y"]] ||
                   [[set allObjects] count] != 1 || [set anyObject] == nil ||
                   count_by_fast_enumeration(set) != 1))
    res = -3;
  [set release];

  [pool drain];
  return res;
}

int test_NSDictionary_objectsAndKeys_empty() {
  NSDictionary *dict = [NSDictionary dictionaryWithObjectsAndKeys:nil];
  if (!dict || [dict count] != 0)
    return -1;
  dict = [[NSDictionary alloc] initWithObjectsAndKeys:nil];
  int res = (dict && [dict count] == 0) ? 0 : -2;
  [dict release];
  return res;
}

int test_NSDictionary_values() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSString *a = [NSString stringWithUTF8String:"a"];
  NSString *b = [NSString stringWithUTF8String:"b"];
  NSString *c = [NSString stringWithUTF8String:"c"];
  NSString *x = [NSString stringWithUTF8String:"x"];
  NSString *y = [NSString stringWithUTF8String:"y"];
  NSDictionary *dict = [NSDictionary
      dictionaryWithObjects:[NSArray arrayWithObjects:x, y, x, nil]
                    forKeys:[NSArray arrayWithObjects:a, b, c, nil]];

  int res = 0;
  NSArray *values = [dict allValues];
  int xs = 0, ys = 0;
  for (NSUInteger i = 0; i < [values count]; i++) {
    id v = [values objectAtIndex:i];
    xs += v == x;
    ys += v == y;
  }
  if ([values count] != 3 || xs != 2 || ys != 1)
    res = -1;

  NSArray *keys = [dict allKeysForObject:x];
  if (res == 0 && ([keys count] != 2 || [[dict allKeysForObject:b] count]))
    res = -2;

  int count = 0;
  NSEnumerator *e = [dict objectEnumerator];
  while ([e nextObject])
    count++;
  if (res == 0 && count != 3)
    res = -3;

  count = 0;
  e = [dict keyEnumerator];
  for (id key; (key = [e nextObject]);)
    count += [dict objectForKey:key] != nil;
  if (res == 0 && count != 3)
    res = -4;

  NSMutableDictionary *mutable = [NSMutableDictionary new];
  [mutable setObject:x forKey:a];
  e = [mutable keyEnumerator];
  if (res == 0 && ([e nextObject] != a || [e nextObject]))
    res = -5;
  [mutable release];

  [pool drain];
  return res;
}

int test_CFMutableDictionary_NullCallbacks() {
  CFMutableDictionaryRef dict = CFDictionaryCreateMutable(NULL, 0, NULL, NULL);
  if (dict == NULL) {
    return -1;
  }

  const char *key = "Key";
  const char *value = "Value";
  CFDictionaryAddValue(dict, key, value);
  const void *retrievedValue = CFDictionaryGetValue(dict, key);
  if (retrievedValue != value) {
    CFRelease(dict);
    return -2;
  }

  const char *valueNew = "NewValue";
  CFDictionaryAddValue(dict, key, valueNew);
  retrievedValue = CFDictionaryGetValue(dict, key);
  if (retrievedValue != value) {
    CFRelease(dict);
    return -3;
  }

  CFDictionarySetValue(dict, key, NULL);
  retrievedValue = CFDictionaryGetValue(dict, key);
  if (retrievedValue != NULL) {
    CFRelease(dict);
    return -4;
  }

  CFDictionarySetValue(dict, key, valueNew);
  retrievedValue = CFDictionaryGetValue(dict, key);
  if (retrievedValue != valueNew) {
    CFRelease(dict);
    return -5;
  }

  CFDictionaryRemoveValue(dict, key);
  retrievedValue = CFDictionaryGetValue(dict, key);
  if (retrievedValue != NULL) {
    CFRelease(dict);
    return -6;
  }

  CFDictionaryAddValue(dict, key, value);
  retrievedValue = CFDictionaryGetValue(dict, key);
  if (retrievedValue != value) {
    CFRelease(dict);
    return -7;
  }

  CFIndex count = CFDictionaryGetCount(dict);
  if (count != 1) {
    CFRelease(dict);
    return -8;
  }

  const void **keys = malloc(sizeof(char *) * count);
  const void **values = malloc(sizeof(char *) * count);
  CFDictionaryGetKeysAndValues(dict, keys, values);
  if (keys[0] != key || values[0] != value) {
    free(keys);
    free(values);
    CFRelease(dict);
    return -9;
  }
  free(keys);
  free(values);

  CFDictionaryRemoveAllValues(dict);
  count = CFDictionaryGetCount(dict);
  if (count != 0) {
    CFRelease(dict);
    return -10;
  }

  count = CFDictionaryGetCount(dict);
  if (count != 0) {
    CFRelease(dict);
    return -11;
  }

  CFRelease(dict);
  return 0;
}

// Counters for checking key/value callbacks
static int keyRetainCount = 0;
static int keyReleaseCount = 0;
static int keyEqualCount = 0;
static int keyHashCount = 0;
static int valueRetainCount = 0;
static int valueReleaseCount = 0;
static int valueEqualCount = 0;

// Custom CFDictionary key/value callbacks
const void *TestKeyRetain(CFAllocatorRef allocator, const void *value) {
  keyRetainCount++;
  if (value == NULL) {
    return NULL;
  }
  return strdup((const char *)value);
}
void TestKeyRelease(CFAllocatorRef allocator, const void *value) {
  keyReleaseCount++;
  if (value == NULL) {
    return;
  }
  free((void *)value);
}
Boolean TestKeyEqual(const void *value1, const void *value2) {
  keyEqualCount++;
  if (value1 == value2) {
    return 1;
  }
  if (value1 == NULL || value2 == NULL) {
    return 0;
  }
  return strcmp((const char *)value1, (const char *)value2) == 0;
}
CFHashCode TestKeyHash(const void *value) {
  keyHashCount++;
  return (value == NULL) ? 0 : 5;
}
const void *TestValueRetain(CFAllocatorRef allocator, const void *value) {
  valueRetainCount++;
  return (value == NULL) ? NULL : strdup((const char *)value);
}
void TestValueRelease(CFAllocatorRef allocator, const void *value) {
  valueReleaseCount++;
  if (value == NULL) {
    return;
  }
  free((void *)value);
}
Boolean TestValueEqual(const void *value1, const void *value2) {
  valueEqualCount++;
  if (value1 == value2) {
    return 1;
  }
  if (value1 == NULL || value2 == NULL) {
    return 0;
  }
  return strcmp((const char *)value1, (const char *)value2) == 0;
}
CFDictionaryKeyCallBacks testKeyCallBacks = {0, // version
                                             TestKeyRetain,
                                             TestKeyRelease,
                                             NULL,
                                             TestKeyEqual,
                                             TestKeyHash};
CFDictionaryValueCallBacks testValueCallBacks = {
    0, // version
    TestValueRetain, TestValueRelease, NULL, TestValueEqual};

int test_CFMutableDictionary_CustomCallbacks_PrimitiveTypes() {
  // Reset counters
  keyRetainCount = keyReleaseCount = keyEqualCount = keyHashCount = 0;
  valueRetainCount = valueReleaseCount = valueEqualCount = 0;

  CFMutableDictionaryRef dict = CFDictionaryCreateMutable(
      NULL, 0, &testKeyCallBacks, &testValueCallBacks);
  if (dict == NULL) {
    return -1;
  }

  CFIndex count = CFDictionaryGetCount(dict);
  if (count != 0) {
    CFRelease(dict);
    return -2;
  }

  const char *key = "Key";
  const char *value = "Value";
  CFDictionaryAddValue(dict, key, value);

  // Hash key function should be called at least once
  if (keyRetainCount != 1 || keyHashCount < 1 || valueRetainCount != 1) {
    CFRelease(dict);
    return -3;
  }

  count = CFDictionaryGetCount(dict);
  if (count != 1) {
    CFRelease(dict);
    return -4;
  }

  const void *retrievedValue = CFDictionaryGetValue(dict, key);
  if (retrievedValue == NULL) {
    CFRelease(dict);
    return -5;
  }
  if (strcmp((const char *)retrievedValue, value) != 0) {
    CFRelease(dict);
    return -6;
  }
  if (keyEqualCount < 1) {
    CFRelease(dict);
    return -7;
  }

  const char *valueNew = "NewValue";
  CFDictionaryAddValue(dict, key, valueNew);
  // The key already exists, so the value should not be added
  if (keyRetainCount != 1 || valueRetainCount != 1) {
    CFRelease(dict);
    return -8;
  }

  count = CFDictionaryGetCount(dict);
  if (count != 1) {
    CFRelease(dict);
    return -9;
  }

  retrievedValue = CFDictionaryGetValue(dict, key);
  if (strcmp((const char *)retrievedValue, value) != 0) {
    CFRelease(dict);
    return -10;
  }

  CFDictionarySetValue(dict, key, NULL);
  if (valueReleaseCount != 1 || valueRetainCount != 2) {
    CFRelease(dict);
    return -11;
  }

  // Check that count is 1 after setting value to NULL
  // (NULL is a valid value for CFDictionary!)
  count = CFDictionaryGetCount(dict);
  if (count != 1) {
    CFRelease(dict);
    return -12;
  }

  retrievedValue = CFDictionaryGetValue(dict, key);
  if (retrievedValue != NULL) {
    CFRelease(dict);
    return -13;
  }
  if (keyReleaseCount != 1 || valueReleaseCount != 1) {
    CFRelease(dict);
    return -14;
  }

  CFDictionarySetValue(dict, key, valueNew);
  if (keyReleaseCount != 2 || valueReleaseCount != 2) {
    CFRelease(dict);
    return -15;
  }
  if (valueRetainCount != 3) {
    CFRelease(dict);
    return -16;
  }

  count = CFDictionaryGetCount(dict);
  if (count != 1) {
    CFRelease(dict);
    return -17;
  }

  retrievedValue = CFDictionaryGetValue(dict, key);
  if (retrievedValue == NULL ||
      strcmp((const char *)retrievedValue, valueNew) != 0) {
    CFRelease(dict);
    return -18;
  }
  if (keyReleaseCount != 2 || valueReleaseCount != 2) {
    CFRelease(dict);
    return -19;
  }

  CFDictionaryRemoveValue(dict, key);
  if (keyReleaseCount != 3 || valueReleaseCount != 3) {
    CFRelease(dict);
    return -20;
  }

  count = CFDictionaryGetCount(dict);
  if (count != 0) {
    CFRelease(dict);
    return -21;
  }

  retrievedValue = CFDictionaryGetValue(dict, key);
  if (retrievedValue != NULL) {
    CFRelease(dict);
    return -22;
  }
  if (keyRetainCount != 3 || valueRetainCount != 3) {
    CFRelease(dict);
    return -23;
  }

  CFDictionaryAddValue(dict, key, value);
  if (keyRetainCount != 4 || valueRetainCount != 4) {
    CFRelease(dict);
    return -24;
  }

  count = CFDictionaryGetCount(dict);
  if (count != 1) {
    CFRelease(dict);
    return -25;
  }

  retrievedValue = CFDictionaryGetValue(dict, key);
  if (retrievedValue == NULL ||
      strcmp((const char *)retrievedValue, value) != 0) {
    CFRelease(dict);
    return -26;
  }

  count = CFDictionaryGetCount(dict);
  if (count != 1) {
    CFRelease(dict);
    return -27;
  }

  const void **keys = malloc(sizeof(void *) * count);
  const void **values = malloc(sizeof(void *) * count);
  CFDictionaryGetKeysAndValues(dict, keys, values);
  if (strcmp((const char *)keys[0], key) != 0 ||
      strcmp((const char *)values[0], value) != 0) {
    free(keys);
    free(values);
    CFRelease(dict);
    return -28;
  }
  free(keys);
  free(values);
  if (keyReleaseCount != 3 || valueReleaseCount != 3) {
    CFRelease(dict);
    return -29;
  }

  CFDictionaryRemoveAllValues(dict);
  if (keyReleaseCount != 4 || valueReleaseCount != 4) {
    CFRelease(dict);
    return -30;
  }

  count = CFDictionaryGetCount(dict);
  if (count != 0) {
    CFRelease(dict);
    return -31;
  }

  // Check that value equality callback was not called (based on macOS behavior)
  if (valueEqualCount != 0) {
    CFRelease(dict);
    return -32;
  }

  CFRelease(dict);
  return 0;
}

// Counters for retain and release.
//
// We couldn't relay on the retainCounts of the objects directly
// as Objective-C retainCount method is meant to be for debug
// purposes only and modern versions are using tagged pointers anyway,
// thus return value of this method can be meaningless.
// Instead, we hook counter to the retain/release callbacks
// and check for changes in deltas
// (because actual counts could be different between implementations).
static int retainCount = 0;
static int releaseCount = 0;

// Callbacks similar to kCFTypeDictionaryKeyCallBacks and
// kCFTypeDictionaryValueCallBacks
const void *CFRetainWrapper(CFAllocatorRef allocator, const void *value) {
  retainCount++;
  return CFRetain(value);
}

void CFReleaseWrapper(CFAllocatorRef allocator, const void *value) {
  releaseCount++;
  CFRelease(value);
}
CFHashCode CFHashWrapper(const void *value) { return CFHash(value); }
Boolean CFEqualWrapper(const void *value1, const void *value2) {
  return CFEqual(value1, value2);
}
CFDictionaryKeyCallBacks testDefaultKeyCallBacks = {
    0, // version
    CFRetainWrapper,
    CFReleaseWrapper,
    NULL, // stub of CFCopyDescription
    CFEqualWrapper,
    CFHashWrapper};
CFDictionaryValueCallBacks testDefaultValueCallBacks = {
    0, // version
    CFRetainWrapper, CFReleaseWrapper,
    NULL, // stub of CFCopyDescription
    CFEqualWrapper};

int test_CFMutableDictionary_CustomCallbacks_CFTypes() {
  // Reset counters
  retainCount = 0;
  releaseCount = 0;

  CFMutableDictionaryRef dict = CFDictionaryCreateMutable(
      NULL, 0, &testDefaultKeyCallBacks, &testDefaultValueCallBacks);
  if (dict == NULL) {
    return -1;
  }

  CFStringRef key =
      CFStringCreateWithCString(NULL, "Key", kCFStringEncodingASCII);
  CFStringRef value =
      CFStringCreateWithCString(NULL, "Value", kCFStringEncodingASCII);
  if (key == NULL || value == NULL) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(dict);
    return -2;
  }

  // Create copies to be stored in the dictionary
  CFStringRef key1 =
      CFStringCreateWithCString(NULL, "Key", kCFStringEncodingASCII);
  CFStringRef value1 =
      CFStringCreateWithCString(NULL, "Value", kCFStringEncodingASCII);

  int retainCountBefore = retainCount;
  int releaseCountBefore = releaseCount;

  CFDictionaryAddValue(dict, key1, value1);

  int deltaRetain = retainCount - retainCountBefore;
  int deltaRelease = releaseCount - releaseCountBefore;
  // For the purpose of this test, we only care about delta between
  // retain and release counts, e.g. receiving 1 retain and 1 release
  // has the same net effect as receiving 2 retains and 2 releases,
  // as delta for both of them is 0
  int globalDelta = deltaRetain - deltaRelease;

  if (globalDelta != 2) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(key1);
    CFRelease(value1);
    CFRelease(dict);
    return -3;
  }

  // Release key1 and value1 since the dictionary has retained them
  CFRelease(key1);
  CFRelease(value1);

  const void *retrievedValue = CFDictionaryGetValue(dict, key);
  if (retrievedValue == NULL) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(dict);
    return -4;
  }
  if (!CFEqual((CFStringRef)retrievedValue, value)) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(dict);
    return -5;
  }

  CFStringRef valueNew =
      CFStringCreateWithCString(NULL, "NewValue", kCFStringEncodingASCII);
  if (valueNew == NULL) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(dict);
    return -6;
  }

  retainCountBefore = retainCount;
  releaseCountBefore = releaseCount;

  CFDictionaryAddValue(dict, key, valueNew);

  // Since the key already exists, the new value should not be added
  deltaRetain = retainCount - retainCountBefore;
  deltaRelease = releaseCount - releaseCountBefore;
  globalDelta = deltaRetain - deltaRelease;

  if (globalDelta != 0) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(valueNew);
    CFRelease(dict);
    return -7;
  }

  retrievedValue = CFDictionaryGetValue(dict, key);
  if (!CFEqual((CFStringRef)retrievedValue, value)) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(valueNew);
    CFRelease(dict);
    return -8;
  }

  retainCountBefore = retainCount;
  releaseCountBefore = releaseCount;

  CFDictionarySetValue(dict, key, valueNew);

  deltaRetain = retainCount - retainCountBefore;
  deltaRelease = releaseCount - releaseCountBefore;
  globalDelta = deltaRetain - deltaRelease;

  if (globalDelta != 0) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(valueNew);
    CFRelease(dict);
    return -9;
  }

  retrievedValue = CFDictionaryGetValue(dict, key);
  if (!CFEqual((CFStringRef)retrievedValue, valueNew)) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(valueNew);
    CFRelease(dict);
    return -10;
  }

  retainCountBefore = retainCount;
  releaseCountBefore = releaseCount;

  CFDictionaryRemoveValue(dict, key);

  deltaRetain = retainCount - retainCountBefore;
  deltaRelease = releaseCount - releaseCountBefore;
  // The dictionary should release the key and value
  // So delta should be -2
  globalDelta = deltaRetain - deltaRelease;

  if (globalDelta != -2) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(valueNew);
    CFRelease(dict);
    return -11;
  }

  retrievedValue = CFDictionaryGetValue(dict, key);
  if (retrievedValue != NULL) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(valueNew);
    CFRelease(dict);
    return -12;
  }

  retainCountBefore = retainCount;
  releaseCountBefore = releaseCount;

  CFDictionaryAddValue(dict, key, value);

  deltaRetain = retainCount - retainCountBefore;
  deltaRelease = releaseCount - releaseCountBefore;
  // The dictionary should retain the key and value
  // So delta should be +2
  globalDelta = deltaRetain - deltaRelease;

  if (globalDelta != 2) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(valueNew);
    CFRelease(dict);
    return -13;
  }

  retrievedValue = CFDictionaryGetValue(dict, key);
  if (!CFEqual((CFStringRef)retrievedValue, value)) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(valueNew);
    CFRelease(dict);
    return -14;
  }

  CFIndex count = CFDictionaryGetCount(dict);
  if (count != 1) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(valueNew);
    CFRelease(dict);
    return -15;
  }

  const void **keys = malloc(sizeof(void *) * count);
  const void **values = malloc(sizeof(void *) * count);
  if (keys == NULL || values == NULL) {
    free(keys);
    free(values);
    CFRelease(key);
    CFRelease(value);
    CFRelease(valueNew);
    CFRelease(dict);
    return -16;
  }
  CFDictionaryGetKeysAndValues(dict, keys, values);

  if (!CFEqual((CFStringRef)keys[0], key) ||
      !CFEqual((CFStringRef)values[0], value)) {
    free(keys);
    free(values);
    CFRelease(key);
    CFRelease(value);
    CFRelease(valueNew);
    CFRelease(dict);
    return -17;
  }
  free(keys);
  free(values);

  retainCountBefore = retainCount;
  releaseCountBefore = releaseCount;

  CFDictionaryRemoveAllValues(dict);

  deltaRetain = retainCount - retainCountBefore;
  deltaRelease = releaseCount - releaseCountBefore;
  // The dictionary should release the key and value
  // So delta should be -2
  globalDelta = deltaRetain - deltaRelease;

  if (globalDelta != -2) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(valueNew);
    CFRelease(dict);
    return -18;
  }

  count = CFDictionaryGetCount(dict);
  if (count != 0) {
    CFRelease(key);
    CFRelease(value);
    CFRelease(valueNew);
    CFRelease(dict);
    return -19;
  }

  CFRelease(key);
  CFRelease(value);
  CFRelease(valueNew);
  CFRelease(dict);

  return 0;
}

int test_lrint() {
  struct {
    double input;
    long int expected;
  } test_cases[] = {
      {0.0, 0L},
      {0.5, 0L},
      {1.0, 1L},
      {1.5, 2L},
      {2.0, 2L},
      {2.5, 2L},
      {3.0, 3L},
      {3.5, 4L},
      {4.5, 4L},
      {5.5, 6L},
      {-0.0, 0L},
      {-0.5, 0L},
      {-1.0, -1L},
      {-1.5, -2L},
      {-2.0, -2L},
      {-2.5, -2L},
      {-3.0, -3L},
      {-3.5, -4L},
      {-4.5, -4L},
      {-5.5, -6L},
      {1.4999999999, 1L},
      {1.5000000001, 2L},
      {-1.4999999999, -1L},
      {-1.5000000001, -2L},
      // Around INT_MAX
      {2147483647.0, 2147483647L},
      {2147483646.5, 2147483646L},
      {2147483647.4, 2147483647L},
      // Around INT_MIN
      {-2147483648.0, -2147483648L},
      {-2147483648.5, -2147483648L},
      {-2147483647.5, -2147483648L},
  };
  int num_tests = sizeof(test_cases) / sizeof(test_cases[0]);
  for (int i = 0; i < num_tests; i++) {
    double input = test_cases[i].input;
    long int expected = test_cases[i].expected;
    long int result = lrint(input);
    if (result != expected) {
      return -(i + 1);
    }
  }

  struct {
    float input;
    long int expected;
  } test_cases_f[] = {
      {0.0f, 0L},
      {0.5f, 0L},
      {1.0f, 1L},
      {1.5f, 2L},
      {2.0f, 2L},
      {2.5f, 2L},
      {3.0f, 3L},
      {3.5f, 4L},
      {4.5f, 4L},
      {5.5f, 6L},
      {-0.0f, 0L},
      {-0.5f, 0L},
      {-1.0f, -1L},
      {-1.5f, -2L},
      {-2.0f, -2L},
      {-2.5f, -2L},
      {-3.0f, -3L},
      {-3.5f, -4L},
      {-4.5f, -4L},
      {-5.5f, -6L},
      {1.4999999f, 1L},
      {1.5000001f, 2L},
      {-1.4999999f, -1L},
      {-1.5000001f, -2L},
#ifdef DEFINE_ME_WHEN_BUILDING_ON_MACOS
      // on macOS `long int` is 8 bytes
      {2147483648.0f, 2147483648L},
#else
      {2147483648.0f, 2147483647L}
#endif
  };
  int num_tests_f = sizeof(test_cases_f) / sizeof(test_cases_f[0]);
  for (int i = 0; i < num_tests_f; i++) {
    float input = test_cases_f[i].input;
    long int expected = test_cases_f[i].expected;
    long int result = lrintf(input);
    if (result != expected) {
      return -(num_tests + i + 1);
    }
  }

  return 0;
}

int test_fesetround() {
  int default_rounding = fegetround();
  if (default_rounding != FE_TONEAREST) {
    return -1;
  }
  if (lrint(+11.5) != +12.0 || lrint(+12.5) != +12.0 || lrint(-11.5) != -12.0) {
    return -2;
  }
  int res = fesetround(FE_TOWARDZERO);
  if (res != 0) {
    return -3;
  }
  if (lrint(+11.5) != +11.0 || lrint(+12.5) != +12.0 || lrint(-11.5) != -11.0) {
    return -4;
  }
  res = fesetround(default_rounding);
  if (res != 0) {
    return -5;
  }
  return 0;
}

int test_ldexp() {
  struct {
    double x;
    int n;
    double expected;
  } test_cases[] = {
      {0.0, 5, 0.0},  {-0.0, -3, -0.0}, {1.0, 0, 1.0},   {1.0, 1, 2.0},
      {1.0, -1, 0.5}, {2.5, 3, 20.0},   {3.0, -2, 0.75},
  };
  int num_tests = sizeof(test_cases) / sizeof(test_cases[0]);
  for (int i = 0; i < num_tests; i++) {
    double x = test_cases[i].x;
    int n = test_cases[i].n;
    double expected = test_cases[i].expected;
    double result = ldexp(x, n);

    if (expected != result) {
      return -(i + 1);
    }
  }

  struct {
    float x;
    int n;
    float expected;
  } test_cases_f[] = {
      {0.0f, 5, 0.0f},  {-0.0f, -3, -0.0f}, {1.0f, 0, 1.0f},   {1.0f, 1, 2.0f},
      {1.0f, -1, 0.5f}, {2.5f, 3, 20.0f},   {3.0f, -2, 0.75f},
  };
  int num_tests_f = sizeof(test_cases_f) / sizeof(test_cases_f[0]);
  for (int i = 0; i < num_tests_f; i++) {
    float x = test_cases_f[i].x;
    int n = test_cases_f[i].n;
    float expected = test_cases_f[i].expected;
    float result = ldexpf(x, n);

    if (expected != result) {
      return -(num_tests + i + 1);
    }
  }

  return 0;
}

// Just for readability, similar to _CTYPE_* constants
#define MASK_RUNE_ALPHA 0x00100L
#define MASK_RUNE_CONTROL 0x00200L
#define MASK_RUNE_DIGIT 0x00400L
#define MASK_RUNE_GRAPH 0x00800L
#define MASK_RUNE_LOWER 0x01000L
#define MASK_RUNE_PUNCT 0x02000L
#define MASK_RUNE_SPACE 0x04000L
#define MASK_RUNE_UPPER 0x08000L
#define MASK_RUNE_XDIGIT 0x10000L
#define MASK_RUNE_BLANK 0x20000L
#define MASK_RUNE_PRINT 0x40000L

int test_maskrune() {
  struct {
    char c;
    unsigned long mask;
    int expected;
  } test_cases[] = {
      {'A', MASK_RUNE_ALPHA, 256},    {'A', MASK_RUNE_UPPER, 32768},
      {'A', MASK_RUNE_GRAPH, 2048},   {'A', MASK_RUNE_LOWER, 0},

      {'z', MASK_RUNE_ALPHA, 256},    {'z', MASK_RUNE_LOWER, 4096},
      {'z', MASK_RUNE_GRAPH, 2048},   {'z', MASK_RUNE_UPPER, 0},

      {'5', MASK_RUNE_DIGIT, 1024},   {'5', MASK_RUNE_XDIGIT, 65536},
      {'5', MASK_RUNE_ALPHA, 0},

      {'?', MASK_RUNE_PUNCT, 8192},   {'?', MASK_RUNE_GRAPH, 2048},
      {'?', MASK_RUNE_PRINT, 262144}, {'?', MASK_RUNE_ALPHA, 0},

      {' ', MASK_RUNE_SPACE, 16384},  {' ', MASK_RUNE_BLANK, 131072},
      {' ', MASK_RUNE_PRINT, 262144}, {' ', MASK_RUNE_GRAPH, 0},

      {'\n', MASK_RUNE_CONTROL, 512}, {'\n', MASK_RUNE_PRINT, 0},
      {'\n', MASK_RUNE_GRAPH, 0},

      {'F', MASK_RUNE_XDIGIT, 65536}, {'G', MASK_RUNE_XDIGIT, 0},
  };

  int num_tests = sizeof(test_cases) / sizeof(test_cases[0]);
  for (int i = 0; i < num_tests; i++) {
    char c = test_cases[i].c;
    unsigned long mask = test_cases[i].mask;
    int expected = test_cases[i].expected;
    int result = __maskrune(c, mask);

    if (expected != result) {
      return -(i + 1);
    }
  }
  return 0;
}

int test_frexpf(void) {
  int exp_val;
  float m;

  /* Test 1: 8.0f = 0.5 * 2^4 */
  m = frexpf(8.0f, &exp_val);
  if (m != 0.5f || exp_val != 4)
    return -1;

  /* Test 2: 4.0f = 0.5 * 2^3 */
  m = frexpf(4.0f, &exp_val);
  if (m != 0.5f || exp_val != 3)
    return -2;

  /* Test 3: 0.75f is already normalized: 0.75f * 2^0 = 0.75f */
  m = frexpf(0.75f, &exp_val);
  if (m != 0.75f || exp_val != 0)
    return -3;

  /* Test 4: 1.0f = 0.5 * 2^1 */
  m = frexpf(1.0f, &exp_val);
  if (m != 0.5f || exp_val != 1)
    return -4;

  /* Test 5: 0.125f = 0.5 * 2^-2 */
  m = frexpf(0.125f, &exp_val);
  if (m != 0.5f || exp_val != -2)
    return -5;

  /* Test 6: 0.0f should return 0.0f and exponent 0 */
  m = frexpf(0.0f, &exp_val);
  if (m != 0.0f || exp_val != 0)
    return -6;

  /* Test 7: Negative value, -8.0f = -0.5 * 2^4 */
  m = frexpf(-8.0f, &exp_val);
  if (m != -0.5f || exp_val != 4)
    return -7;

  /* Test 8: -0.0f should be preserved (check with signbit) */
  m = frexpf(-0.0f, &exp_val);
  if (m != 0.0f || exp_val != 0)
    return -8;

  return 0;
}

int test_frexp() {
  double value, frac;
  int exp;

  // Test 1: 0.0 -> should return 0.0 and exponent 0.
  value = 0.0;
  frac = frexp(value, &exp);
  if (frac != 0.0 || exp != 0) {
    return -1;
  }

  // Test 2: 8.0 -> 8.0 = 0.5 * 2^4, so fraction 0.5 and exponent 4.
  value = 8.0;
  frac = frexp(value, &exp);
  if (frac != 0.5 || exp != 4) {
    return -2;
  }

  // Test 3: 0.75 -> already normalized, should return 0.75 and exponent 0.
  value = 0.75;
  frac = frexp(value, &exp);
  if (frac != 0.75 || exp != 0) {
    return -3;
  }

  // Test 4: -4.0 -> -4.0 = -0.5 * 2^3, so fraction -0.5 and exponent 3.
  value = -4.0;
  frac = frexp(value, &exp);
  if (frac != -0.5 || exp != 3) {
    return -4;
  }

  // Test 5: 1.0 -> 1.0 = 0.5 * 2^1, so fraction 0.5 and exponent 1.
  value = 1.0;
  frac = frexp(value, &exp);
  if (frac != 0.5 || exp != 1) {
    return -5;
  }

  // Test 6: pi -> 3.141592653589793 = (pi/4) * 2^2, expect fraction
  // ~0.7853981633974483 and exponent 2.
  value = 3.141592653589793;
  frac = frexp(value, &exp);
  if (exp != 2 || fabs(frac - (3.141592653589793 / 4.0)) > 1e-15) {
    return -6;
  }

  return 0;
}

void jmpfunction(jmp_buf env_buf) { longjmp(env_buf, 432); }

int test_setjmp() {
  int val;
  jmp_buf env_buffer;

  /* save calling environment for longjmp */
  val = setjmp(env_buffer);

  if (val != 0) {
    return val == 432 ? 0 : -2;
  }

  jmpfunction(env_buffer);

  return -1;
}

int test_inet_addr() {
  unsigned int res = inet_addr("127.0.0.1");
  if (res != 16777343) {
    return -1;
  }
  return 0;
}

int test_inet_ntop() {
  struct in_addr addr;
  char buffer[16]; // INET_ADDRSTRLEN

  unsigned int res = inet_addr("127.0.0.1");
  if (res != 16777343) {
    return -1;
  }

  addr.s_addr = res;
  if (inet_ntop(2, &addr, buffer, sizeof(buffer)) == NULL) {
    return -2;
  }

  if (strcmp(buffer, "127.0.0.1") != 0) {
    return -3;
  }

  return 0;
}

int test_inet_ntoa() {
  struct in_addr addr;
  addr.s_addr = inet_addr("192.168.10.255");
  if (strcmp(inet_ntoa(addr), "192.168.10.255") != 0) {
    return -1;
  }
  return 0;
}

int test_inet_pton() {
  const char *ip_str = "127.0.0.1";
  struct in_addr addr;

  int res = inet_pton(2, ip_str, &addr);
  if (res <= 0) {
    return -1;
  }
  if (addr.s_addr != 16777343) {
    return -2;
  }
  return 0;
}

int test_case_CFURL(const char *basePathCStr, const char *urlPathCStr,
                    const char *fileNameCStr,
                    const char *expectedAppendedCStr) {
  CFURLRef url = CFURLCreateFromFileSystemRepresentation(
      NULL, (uint8_t *)urlPathCStr, strlen(urlPathCStr),
      1 // isDirectory
  );
  if (url == NULL) {
    return -1;
  }

  CFStringRef fileName =
      CFStringCreateWithCString(NULL, fileNameCStr, kCFStringEncodingASCII);
  CFURLRef appendedURL =
      CFURLCreateCopyAppendingPathComponent(NULL, url, fileName,
                                            0 // isDirectory
      );
  CFRelease(fileName);
  if (appendedURL == NULL) {
    CFRelease(url);
    return -2;
  }

  CFStringRef gotPath =
      CFURLCopyFileSystemPath(appendedURL, 0); // kCFURLPOSIXPathStyle
  if (gotPath == NULL) {
    CFRelease(appendedURL);
    CFRelease(url);
    return -3;
  }

  CFStringRef expectedAppended = CFStringCreateWithCString(
      NULL, expectedAppendedCStr, kCFStringEncodingASCII);
  if (!CFEqual(gotPath, expectedAppended)) {
    CFRelease(expectedAppended);
    CFRelease(gotPath);
    CFRelease(appendedURL);
    CFRelease(url);
    return -4;
  }
  CFRelease(expectedAppended);
  CFRelease(gotPath);

  CFURLRef deletedURL =
      CFURLCreateCopyDeletingLastPathComponent(NULL, appendedURL);
  if (deletedURL == NULL) {
    CFRelease(appendedURL);
    CFRelease(url);
    return -5;
  }

  gotPath = CFURLCopyFileSystemPath(deletedURL, 0); // kCFURLPOSIXPathStyle
  if (gotPath == NULL) {
    CFRelease(deletedURL);
    CFRelease(appendedURL);
    CFRelease(url);
    return -6;
  }

  CFStringRef expectedBase =
      CFStringCreateWithCString(NULL, basePathCStr, kCFStringEncodingASCII);
  if (!CFEqual(gotPath, expectedBase)) {
    CFRelease(expectedBase);
    CFRelease(gotPath);
    CFRelease(deletedURL);
    CFRelease(appendedURL);
    CFRelease(url);
    return -7;
  }

  CFRelease(expectedBase);
  CFRelease(gotPath);
  CFRelease(deletedURL);
  CFRelease(appendedURL);
  CFRelease(url);

  return 0;
}

int test_CFURL() {
  // base path, url path, filename, expected path
  int res = test_case_CFURL("/a/b/c", "/a/b/c", "test.txt", "/a/b/c/test.txt");
  if (res != 0) {
    return res;
  }
  res = test_case_CFURL("/a/b/c", "/a/b/c/", "test.txt", "/a/b/c/test.txt");
  if (res != 0) {
    return res - 10;
  }
  res = test_case_CFURL("/a/b/c", "/a/b/c/", "test.txt", "/a/b/c/test.txt");
  if (res != 0) {
    return res - 20;
  }
  return 0;
}

int test_CFNumberCompare_simple() {
  float a = 3.333;
  CFNumberRef aa = CFNumberCreate(NULL, 5, &a); // kCFNumberFloat32Type
  double b = 3.333;
  CFNumberRef bb = CFNumberCreate(NULL, 6, &b); // kCFNumberFloat64Type
  CFComparisonResult res = CFNumberCompare(aa, bb, NULL);
  // `3.333` looses precision as float, thus 2 numbers are not equal
  if (res != kCFCompareLessThan) {
    return -1;
  }
  res = CFNumberCompare(bb, aa, NULL);
  if (res != kCFCompareGreaterThan) {
    return -2;
  }
  int c = -1;
  CFNumberRef cc = CFNumberCreate(NULL, 3, &c); // kCFNumberSInt32Type
  long long d = -1;
  CFNumberRef dd = CFNumberCreate(NULL, 4, &d); // kCFNumberSInt64Type
  res = CFNumberCompare(cc, dd, NULL);
  if (res != kCFCompareEqualTo) {
    return -3;
  }
  char e = 0;
  CFNumberRef ee = CFNumberCreate(NULL, 1, &e); // kCFNumberSInt8Type
  double f = 0.0;
  CFNumberRef ff = CFNumberCreate(NULL, 6, &f); // kCFNumberFloat64Type
  res = CFNumberCompare(ee, ff, NULL);
  if (res != kCFCompareEqualTo) {
    return -4;
  }
  return 0;
}

#ifndef kCFNumberSInt8Type
#define kCFNumberSInt8Type 1
#define kCFNumberSInt16Type 2
#define kCFNumberSInt32Type 3
#define kCFNumberSInt64Type 4
#define kCFNumberFloat32Type 5
#define kCFNumberFloat64Type 6
#endif

static int cmp(CFNumberRef a, CFNumberRef b, CFComparisonResult expected,
               const char *label, int failCode) {
  CFComparisonResult r = CFNumberCompare(a, b, NULL);
  if (r != expected) {
    const char *expStr = expected == kCFCompareLessThan      ? "<"
                         : expected == kCFCompareGreaterThan ? ">"
                                                             : "==";
    const char *gotStr = r == kCFCompareLessThan      ? "<"
                         : r == kCFCompareGreaterThan ? ">"
                                                      : "==";
    printf("FAIL (%d): %s : expected %s, got %s\n", failCode, label, expStr,
           gotStr);
    return failCode;
  }
  return 0;
}

#define MAKE_NUM(var, typeEnum) CFNumberCreate(NULL, typeEnum, &(var))
#define TEST_CMP(aRef, bRef, expected, label, code)                            \
  {                                                                            \
    int _e = cmp(aRef, bRef, expected, label, code);                           \
    if (_e) {                                                                  \
      CFRelease(aRef);                                                         \
      CFRelease(bRef);                                                         \
      return _e;                                                               \
    }                                                                          \
    CFRelease(aRef);                                                           \
    CFRelease(bRef);                                                           \
  }

static int compare_integral_examples(void) {
  /* Cross-width equalities */
  {
    int32_t v32 = -1;
    int64_t v64 = -1;
    CFNumberRef n32 = MAKE_NUM(v32, kCFNumberSInt32Type);
    CFNumberRef n64 = MAKE_NUM(v64, kCFNumberSInt64Type);
    TEST_CMP(n32, n64, kCFCompareEqualTo, "SInt32 -1 == SInt64 -1", -10);
  }
  {
    int8_t z8 = 0;
    double zD = 0.0;
    CFNumberRef n8 = MAKE_NUM(z8, kCFNumberSInt8Type);
    CFNumberRef nD = MAKE_NUM(zD, kCFNumberFloat64Type);
    TEST_CMP(n8, nD, kCFCompareEqualTo, "SInt8 0 == Float64 0.0", -11);
  }

  /* Min / Max ordering across widths */
  {
    int64_t min64 = INT64_MIN;
    int32_t min32 = INT32_MIN;
    CFNumberRef n64 = MAKE_NUM(min64, kCFNumberSInt64Type);
    CFNumberRef n32 = MAKE_NUM(min32, kCFNumberSInt32Type);
    TEST_CMP(n64, n32, kCFCompareLessThan, "INT64_MIN < INT32_MIN", -12);
  }
  {
    int64_t max64 = INT64_MAX;
    int32_t max32 = INT32_MAX;
    CFNumberRef n64 = MAKE_NUM(max64, kCFNumberSInt64Type);
    CFNumberRef n32 = MAKE_NUM(max32, kCFNumberSInt32Type);
    TEST_CMP(n64, n32, kCFCompareGreaterThan, "INT64_MAX > INT32_MAX", -13);
  }
  {
    int16_t min16 = INT16_MIN; /* -32768 */
    int8_t min8 = INT8_MIN;    /* -128   */
    CFNumberRef n16 = MAKE_NUM(min16, kCFNumberSInt16Type);
    CFNumberRef n8 = MAKE_NUM(min8, kCFNumberSInt8Type);
    TEST_CMP(n16, n8, kCFCompareLessThan, "INT16_MIN < INT8_MIN", -14);
  }
  {
    int16_t max16 = INT16_MAX;
    int8_t max8 = INT8_MAX;
    CFNumberRef n16 = MAKE_NUM(max16, kCFNumberSInt16Type);
    CFNumberRef n8 = MAKE_NUM(max8, kCFNumberSInt8Type);
    TEST_CMP(n16, n8, kCFCompareGreaterThan, "INT16_MAX > INT8_MAX", -15);
  }

  /* Extremes vs -1 */
  {
    int64_t min64 = INT64_MIN;
    int64_t neg1 = -1;
    CFNumberRef nMin = MAKE_NUM(min64, kCFNumberSInt64Type);
    CFNumberRef nNeg1 = MAKE_NUM(neg1, kCFNumberSInt64Type);
    TEST_CMP(nMin, nNeg1, kCFCompareLessThan, "INT64_MIN < -1", -16);
  }

  return 0;
}

static int compare_precision_examples(void) {
  /* Original float vs double 3.333 */
  {
    float f = 3.333f;
    double d = 3.333;
    CFNumberRef nf = MAKE_NUM(f, kCFNumberFloat32Type);
    CFNumberRef nd = MAKE_NUM(d, kCFNumberFloat64Type);
    /* float loses precision => float < double (expected) */
    TEST_CMP(nf, nd, kCFCompareLessThan, "float 3.333f < double 3.333", -20);
    /* Reverse */
    float f2 = 3.333f;
    double d2 = 3.333;
    CFNumberRef nf2 = MAKE_NUM(f2, kCFNumberFloat32Type);
    CFNumberRef nd2 = MAKE_NUM(d2, kCFNumberFloat64Type);
    TEST_CMP(nd2, nf2, kCFCompareGreaterThan, "double 3.333 > float 3.333f",
             -21);
  }

  /* 0.1f vs 0.1 (0.1f rounds *up* relative to double literal 0.1) */
  {
    float f = 0.1f;
    double d = 0.1; /* double literal */
    CFNumberRef nf = MAKE_NUM(f, kCFNumberFloat32Type);
    CFNumberRef nd = MAKE_NUM(d, kCFNumberFloat64Type);
    /* 0.1f (promoted) is slightly greater than 0.1 double */
    TEST_CMP(nf, nd, kCFCompareGreaterThan, "0.1f > 0.1 (double)", -22);
  }

  /* INT64_MAX vs its double representation (double rounds) */
  {
    int64_t i = INT64_MAX;        /*  9223372036854775807 */
    double d = (double)INT64_MAX; /* Rounds to 9223372036854775808 */
    CFNumberRef ni = MAKE_NUM(i, kCFNumberSInt64Type);
    CFNumberRef nd = MAKE_NUM(d, kCFNumberFloat64Type);
    TEST_CMP(ni, nd, kCFCompareLessThan,
             "INT64_MAX (exact) < double(INT64_MAX) (rounded up)", -23);
  }

  return 0;
}

static int compare_special_float_values(void) {
  /* Positive vs negative zero */
  {
    double pz = 0.0;
    double nz = -0.0;
    CFNumberRef nP = MAKE_NUM(pz, kCFNumberFloat64Type);
    CFNumberRef nN = MAKE_NUM(nz, kCFNumberFloat64Type);
    TEST_CMP(nP, nN, kCFCompareEqualTo, "+0.0 == -0.0", -24);
  }

  /* Infinities */
  {
    double inf = INFINITY;
    double ninf = -INFINITY;
    double zero = 0.0;

    CFNumberRef nInf = MAKE_NUM(inf, kCFNumberFloat64Type);
    CFNumberRef nZero = MAKE_NUM(zero, kCFNumberFloat64Type);
    TEST_CMP(nInf, nZero, kCFCompareGreaterThan, "Inf  > 0", -25);

    nZero = MAKE_NUM(zero, kCFNumberFloat64Type);
    CFNumberRef nNInf = MAKE_NUM(ninf, kCFNumberFloat64Type);
    TEST_CMP(nNInf, nZero, kCFCompareLessThan, "-Inf < 0", -26);

    nInf = MAKE_NUM(inf, kCFNumberFloat64Type);
    nNInf = MAKE_NUM(ninf, kCFNumberFloat64Type);
    TEST_CMP(nInf, nNInf, kCFCompareGreaterThan, "Inf  > -Inf", -27);
  }

  return 0;
}

static int compare_unsigned_limit_examples(void) {
  /* UINT64_MAX cannot be stored exactly as a signed 64-bit CFNumber.
     We *demonstrate* by comparing a double approximation vs INT64_MAX. */
  {
    double u64d = (double)UINT64_MAX; /* ~1.844674407e19 (loses low bits) */
    int64_t i64max = INT64_MAX;       /*  9.223372036854775807e18 */
    CFNumberRef nUApprox = MAKE_NUM(u64d, kCFNumberFloat64Type);
    CFNumberRef nI64Max = MAKE_NUM(i64max, kCFNumberSInt64Type);
    TEST_CMP(nUApprox, nI64Max, kCFCompareGreaterThan,
             "double(UINT64_MAX) > INT64_MAX", -28);
  }

  /* Similar for smaller widths: compare UINT32_MAX via double vs INT32_MAX
   * (exact vs rounding) */
  {
    double u32d = (double)UINT32_MAX; /* 4294967295 exactly representable */
    int32_t s32max = INT32_MAX;       /* 2147483647 */
    CFNumberRef nU = MAKE_NUM(u32d, kCFNumberFloat64Type);
    CFNumberRef nS = MAKE_NUM(s32max, kCFNumberSInt32Type);
    TEST_CMP(nU, nS, kCFCompareGreaterThan, "double(UINT32_MAX) > INT32_MAX",
             -29);
  }

  /* UINT8_MAX vs INT8_MAX using a wider signed container (int16) for 255 */
  {
    int16_t u8max_as16 = 255; /* representable */
    int8_t s8max = INT8_MAX;  /* 127 */
    CFNumberRef nU = MAKE_NUM(u8max_as16, kCFNumberSInt16Type);
    CFNumberRef nS = MAKE_NUM(s8max, kCFNumberSInt8Type);
    TEST_CMP(nU, nS, kCFCompareGreaterThan, "255 (as SInt16) > INT8_MAX", -30);
  }

  return 0;
}

int test_CFNumberCompare_extended(void) {
  int r;

  r = compare_integral_examples();
  if (r)
    return r;
  r = compare_precision_examples();
  if (r)
    return r;
  r = compare_special_float_values();
  if (r)
    return r;
  r = compare_unsigned_limit_examples();
  if (r)
    return r;

  return 0;
}

int test_memset_pattern() {
  char buf[64];
  // memset_pattern4
  memset_pattern4(buf, "1234", sizeof(buf));
  if (strncmp(buf, "1234123412", 10) != 0) {
    return -1;
  }
  memset(buf, 0, sizeof(buf));
  memset_pattern4(buf, "abcd", 8);
  if (memcmp(buf, "abcdabcd", 8) != 0) {
    return -2;
  }
  memset(buf, 0, sizeof(buf));
  memset_pattern4(buf, "XYZW", 3);
  if (memcmp(buf, "XYZ", 3) != 0) {
    return -3;
  }
  char original_buf[sizeof(buf)];
  memset(buf, 0xAA, sizeof(buf)); // Fill buffer with a known value
  memcpy(original_buf, buf, sizeof(buf));
  memset_pattern4(buf, "1234", 0);
  if (memcmp(buf, original_buf, sizeof(buf)) != 0) {
    return -4;
  }
  memset(buf, 0, sizeof(buf));
  char pattern4_null[] = {'A', '\0', 'B', 'C'};
  char expected4_null[] = {'A', '\0', 'B', 'C', 'A', '\0', 'B'};
  memset_pattern4(buf, pattern4_null, 7);
  if (memcmp(buf, expected4_null, 7) != 0) {
    return -5;
  }
  // memset_pattern8
  unsigned long long pattern8 = 0x0102030405060708;
  char expected8_full[] = "\x08\x07\x06\x05\x04\x03\x02\x01";
  memset(buf, 0, sizeof(buf));
  memset_pattern8(buf, &pattern8, 10);
  if (memcmp(buf, expected8_full, 8) != 0 ||
      memcmp(buf + 8, expected8_full, 2) != 0) {
    return -6;
  }
  memset(buf, 0, sizeof(buf));
  memset_pattern8(buf, &pattern8, 16);
  if (memcmp(buf, expected8_full, 8) != 0 ||
      memcmp(buf + 8, expected8_full, 8) != 0) {
    return -7;
  }
  memset(buf, 0, sizeof(buf));
  memset_pattern8(buf, &pattern8, 5);
  if (memcmp(buf, expected8_full, 5) != 0) {
    return -8;
  }
  // memset_pattern16
  const char *pattern16 = "0123456789ABCDEF";
  memset(buf, 0, sizeof(buf));
  memset_pattern16(buf, pattern16, 20);
  char expected16_trunc[] = "0123456789ABCDEF0123";
  if (memcmp(buf, expected16_trunc, 20) != 0) {
    return -9;
  }
  memset(buf, 0, sizeof(buf));
  memset_pattern16(buf, pattern16, 32);
  char expected16_exact[] = "0123456789ABCDEF0123456789ABCDEF";
  if (memcmp(buf, expected16_exact, 32) != 0) {
    return -10;
  }
  return 0;
}
typedef struct {
  SyncTester *tester;
  BOOL res;
} sync_test_arg;

void *modify(sync_test_arg *arg) {
  SyncTester *tester = arg->tester;
  arg->res = [tester holdAndCheckCounter];
  return NULL;
}
void *try_modify(SyncTester *tester) {
  [tester tryModifyCounter];
  return NULL;
}

int test_synchronized() {
  SyncTester *sync_test = [SyncTester new];
  sync_test_arg *arg = malloc(sizeof(sync_test_arg));
  memset(arg, 0, sizeof(sync_test_arg));
  arg->tester = sync_test;
  pthread_t locking_thread;
  pthread_create(&locking_thread, NULL, (void *(*)(void *)) & modify, arg);
  pthread_t blocked_threads[10];
  for (int i = 0; i < 10; i++) {
    pthread_create(blocked_threads + i, NULL, (void *(*)(void *)) & try_modify,
                   sync_test);
  }
  if (pthread_join(locking_thread, NULL))
    return -1;
  if (!arg->res)
    return -1;
  [sync_test recursiveSyncEnter];
  if (!sync_test.test_ok)
    return -1;
  return 0;
}

bool test_case_CFURLHasDirectoryPath(const char *str) {
  CFURLRef url = CFURLCreateWithBytes(NULL, str, strlen(str),
                                      kCFStringEncodingASCII, NULL);

  if (!url) {
    return false;
  }

  Boolean res = CFURLHasDirectoryPath(url);
  CFRelease(url);
  return res;
}

int test_CFURLCreateAbsoluteURLWithBytes() {
  const char *base_str = "/a/b/";
  CFURLRef base = CFURLCreateFromFileSystemRepresentation(
      NULL, (const UInt8 *)base_str, strlen(base_str), true);
  const char *rel = "c/../d.png";
  CFURLRef url = CFURLCreateAbsoluteURLWithBytes(
      NULL, (const UInt8 *)rel, strlen(rel), kCFStringEncodingUTF8, base, true);
  CFRelease(base);
  if (!url)
    return -1;
  NSString *path = [(NSURL *)url path];
  int res = [path isEqualToString:[NSString stringWithUTF8String:"/a/b/d.png"]]
                ? 0
                : -2;
  CFRelease(url);
  if (res)
    return res;

  const char *full = "http://example.com/x/y";
  url = CFURLCreateAbsoluteURLWithBytes(NULL, (const UInt8 *)full, strlen(full),
                                        kCFStringEncodingASCII, NULL, true);
  if (!url)
    return -3;
  NSString *str = [(NSURL *)url absoluteString];
  res = [str isEqualToString:[NSString stringWithUTF8String:full]] ? 0 : -4;
  CFRelease(url);
  return res;
}

int test_CFBundle_info_keys() {
#ifdef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // The main bundle there is the test program, not TestApp.
  return 0;
#endif
  CFBundleRef bundle = CFBundleGetMainBundle();
  CFStringRef name =
      CFBundleGetValueForInfoDictionaryKey(bundle, kCFBundleNameKey);
  CFStringRef ident =
      CFBundleGetValueForInfoDictionaryKey(bundle, kCFBundleIdentifierKey);
  if (name == NULL ||
      ![(id)name isEqualToString:[NSString stringWithUTF8String:"TestApp"]])
    return -1;
  if (ident == NULL ||
      ![(id)ident
          isEqualToString:[NSString
                              stringWithUTF8String:"com.yourcompany.TestApp"]])
    return -2;
  return 0;
}

int test_CFBundleCopyResourceURLsOfType() {
#ifdef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // macOS finds no resources in an iOS app's flat bundle.
  return 0;
#endif
  CFBundleRef bundle = CFBundleGetMainBundle();
  CFStringRef jpg = CFStringCreateWithCString(NULL, "jpg", 0x0600);
  CFArrayRef urls = CFBundleCopyResourceURLsOfType(bundle, jpg, NULL);
  CFRelease(jpg);
  if (urls == NULL || CFArrayGetCount(urls) != 1) {
    return -1;
  }
  char buf[PATH_BUF_SIZE];
  CFURLRef url = CFArrayGetValueAtIndex(urls, 0);
  if (!CFURLGetFileSystemRepresentation(url, true, (UInt8 *)buf,
                                        PATH_BUF_SIZE)) {
    return -2;
  }
  const char *name = strrchr(buf, '/');
  if (name == NULL || strcmp(name, "/test_1x1_black_pixel.jpg") != 0) {
    return -3;
  }
  // The URLs are relative to the resources folder.
  if (!CFURLGetFileSystemRepresentation(url, false, (UInt8 *)buf,
                                        PATH_BUF_SIZE) ||
      strcmp(buf, "test_1x1_black_pixel.jpg") != 0) {
    return -5;
  }
  CFRelease(urls);
  CFStringRef none = CFStringCreateWithCString(NULL, "nonexistent", 0x0600);
  urls = CFBundleCopyResourceURLsOfType(bundle, none, NULL);
  CFRelease(none);
  if (urls == NULL || CFArrayGetCount(urls) != 0) {
    return -4;
  }
  CFRelease(urls);
  return 0;
}

int test_CFURLHasDirectoryPath() {
  if (test_case_CFURLHasDirectoryPath("/a/b"))
    return -1;
  if (!test_case_CFURLHasDirectoryPath("/a/b/"))
    return -2;
  if (!test_case_CFURLHasDirectoryPath("/"))
    return -3;
  if (test_case_CFURLHasDirectoryPath("//"))
    return -4;
  if (test_case_CFURLHasDirectoryPath("//a"))
    return -5;
  if (!test_case_CFURLHasDirectoryPath("//a/"))
    return -6;
  if (!test_case_CFURLHasDirectoryPath("///"))
    return -7;
  if (!test_case_CFURLHasDirectoryPath("////"))
    return -8;
  if (!test_case_CFURLHasDirectoryPath("."))
    return -9;
  if (!test_case_CFURLHasDirectoryPath(".."))
    return -10;
  if (test_case_CFURLHasDirectoryPath("..."))
    return -11;
  if (!test_case_CFURLHasDirectoryPath("/.."))
    return -12;
  if (test_case_CFURLHasDirectoryPath(""))
    return -13;
  return 0;
}

int test_NSMutableString_insertString_atIndex() {
  NSMutableString *str = [NSMutableString stringWithUTF8String:"ac"];
  [str insertString:[NSString stringWithUTF8String:"b"] atIndex:1];
  [str insertString:[NSString stringWithUTF8String:">"] atIndex:0];
  [str insertString:[NSString stringWithUTF8String:"<"] atIndex:4];
  if (!CFEqual(str, [NSString stringWithUTF8String:">abc<"]))
    return -1;
  return 0;
}

int test_NSMutableString_deleteCharactersInRange() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSMutableString *str = [NSMutableString stringWithUTF8String:"abc"];
  NSRange r1 = {0, 3};
  [str deleteCharactersInRange:r1];
  NSString *expected = [NSString stringWithUTF8String:""];
  if (!CFEqual(str, expected)) {
    return -1;
  }
  str = [NSMutableString stringWithUTF8String:"abc"];
  NSRange r2 = {1, 1};
  [str deleteCharactersInRange:r2];
  expected = [NSString stringWithUTF8String:"ac"];
  if (!CFEqual(str, expected)) {
    return -2;
  }
  str = [NSMutableString stringWithUTF8String:"abc"];
  NSRange r3 = {0, 2};
  [str deleteCharactersInRange:r3];
  expected = [NSString stringWithUTF8String:"c"];
  if (!CFEqual(str, expected)) {
    return -3;
  }
  [pool drain];
  return 0;
}

int test_NSString_stringByReplacingOccurrencesOfString() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  // Simple replacement
  NSString *str = [NSString stringWithUTF8String:"hello world"];
  NSString *target = [NSString stringWithUTF8String:"world"];
  NSString *replacement = [NSString stringWithUTF8String:"touchHLE"];
  NSString *res = [str stringByReplacingOccurrencesOfString:target
                                                 withString:replacement];
  NSString *expected = [NSString stringWithUTF8String:"hello touchHLE"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -1;
  }

  // Multiple occurrences
  str = [NSString stringWithUTF8String:"aaa"];
  target = [NSString stringWithUTF8String:"a"];
  replacement = [NSString stringWithUTF8String:"b"];
  res = [str stringByReplacingOccurrencesOfString:target
                                       withString:replacement];
  expected = [NSString stringWithUTF8String:"bbb"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -2;
  }

  // Overlapping occurrences (should not be replaced multiple times)
  str = [NSString stringWithUTF8String:"aaaa"];
  target = [NSString stringWithUTF8String:"aa"];
  replacement = [NSString stringWithUTF8String:"b"];
  res = [str stringByReplacingOccurrencesOfString:target
                                       withString:replacement];
  expected = [NSString stringWithUTF8String:"bb"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -3;
  }

  // No occurrences
  str = [NSString stringWithUTF8String:"hello"];
  target = [NSString stringWithUTF8String:"world"];
  replacement = [NSString stringWithUTF8String:"!"];
  res = [str stringByReplacingOccurrencesOfString:target
                                       withString:replacement];
  expected = [NSString stringWithUTF8String:"hello"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -4;
  }

  // Replace with empty string
  str = [NSString stringWithUTF8String:"hello world"];
  target = [NSString stringWithUTF8String:"world"];
  replacement = [NSString stringWithUTF8String:""];
  res = [str stringByReplacingOccurrencesOfString:target
                                       withString:replacement];
  expected = [NSString stringWithUTF8String:"hello "];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -5;
  }

  // Replace whole string
  str = [NSString stringWithUTF8String:"hello"];
  target = [NSString stringWithUTF8String:"hello"];
  replacement = [NSString stringWithUTF8String:"world"];
  res = [str stringByReplacingOccurrencesOfString:target
                                       withString:replacement];
  expected = [NSString stringWithUTF8String:"world"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -6;
  }

  // Empty target (macOS behavior: returns original string)
  str = [NSString stringWithUTF8String:"hello"];
  target = [NSString stringWithUTF8String:""];
  replacement = [NSString stringWithUTF8String:"!"];
  res = [str stringByReplacingOccurrencesOfString:target
                                       withString:replacement];
  expected = [NSString stringWithUTF8String:"hello"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -7;
  }

  // Source, target and replacement empty
  str = [NSString stringWithUTF8String:""];
  target = [NSString stringWithUTF8String:""];
  replacement = [NSString stringWithUTF8String:""];
  res = [str stringByReplacingOccurrencesOfString:target
                                       withString:replacement];
  expected = [NSString stringWithUTF8String:""];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -8;
  }

  [pool drain];
  return 0;
}

int test_NSString_stringByReplacingOccurrencesOfString_options_range() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  // Case insensitive replacement
  NSString *str = [NSString stringWithUTF8String:"Hello HELLO hello"];
  NSString *target = [NSString stringWithUTF8String:"hello"];
  NSString *replacement = [NSString stringWithUTF8String:"hi"];
  NSRange range = NSMakeRange(0, 17);
  NSString *res =
      [str stringByReplacingOccurrencesOfString:target
                                     withString:replacement
                                        options:NSCaseInsensitiveSearch
                                          range:range];
  NSString *expected = [NSString stringWithUTF8String:"hi hi hi"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -1;
  }

  // Replacement within a range
  str = [NSString stringWithUTF8String:"[hello] hello [hello]"];
  target = [NSString stringWithUTF8String:"hello"];
  replacement = [NSString stringWithUTF8String:"hi"];
  range = NSMakeRange(7, 7); // Only the middle "hello"
  res = [str stringByReplacingOccurrencesOfString:target
                                       withString:replacement
                                          options:0
                                            range:range];
  expected = [NSString stringWithUTF8String:"[hello] hi [hello]"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -2;
  }

  // Case insensitive within a range
  str = [NSString stringWithUTF8String:"AAA aaa AAA"];
  target = [NSString stringWithUTF8String:"AAA"];
  replacement = [NSString stringWithUTF8String:"B"];
  range = NSMakeRange(0, 7); // "AAA aaa"
  res = [str stringByReplacingOccurrencesOfString:target
                                       withString:replacement
                                          options:NSCaseInsensitiveSearch
                                            range:range];
  expected = [NSString stringWithUTF8String:"B B AAA"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -3;
  }

  // Range at the end
  str = [NSString stringWithUTF8String:"hello hello"];
  target = [NSString stringWithUTF8String:"hello"];
  replacement = [NSString stringWithUTF8String:"world"];
  range = NSMakeRange(6, 5);
  res = [str stringByReplacingOccurrencesOfString:target
                                       withString:replacement
                                          options:0
                                            range:range];
  expected = [NSString stringWithUTF8String:"hello world"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -4;
  }

  // Empty range
  str = [NSString stringWithUTF8String:"hello"];
  target = [NSString stringWithUTF8String:"hello"];
  replacement = [NSString stringWithUTF8String:"world"];
  range = NSMakeRange(2, 0);
  res = [str stringByReplacingOccurrencesOfString:target
                                       withString:replacement
                                          options:0
                                            range:range];
  expected = [NSString stringWithUTF8String:"hello"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -5;
  }

  [pool drain];
  return 0;
}

int test_NSString_stringByReplacingCharactersInRange() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSString *str = [NSString stringWithUTF8String:"hello world"];
  NSString *rep = [NSString stringWithUTF8String:"there"];
  NSString *res = [str stringByReplacingCharactersInRange:NSMakeRange(6, 5)
                                               withString:rep];
  if (![res isEqualToString:[NSString stringWithUTF8String:"hello there"]]) {
    [pool drain];
    return -1;
  }
  res = [str stringByReplacingCharactersInRange:NSMakeRange(0, 0)
                                     withString:rep];
  if (![res
          isEqualToString:[NSString stringWithUTF8String:"therehello world"]]) {
    [pool drain];
    return -2;
  }
  [pool drain];
  return 0;
}

int test_CGLayer() {
  uint8_t pixels[8 * 8 * 4];
  memset(pixels, 0, sizeof(pixels));
  CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
  CGContextRef c = CGBitmapContextCreate(pixels, 8, 8, 8, 8 * 4, rgb,
                                         kCGImageAlphaPremultipliedLast);
  CGLayerRef layer = CGLayerCreateWithContext(c, CGSizeMake(4, 4), NULL);
  int res = 0;
  CGSize size = CGLayerGetSize(layer);
  CGContextRef lc = CGLayerGetContext(layer);
  if (size.width != 4 || size.height != 4 || lc == NULL) {
    res = -1;
    goto done;
  }
  // A transparent layer draws nothing.
  CGContextDrawLayerInRect(c, CGRectMake(0, 0, 8, 8), layer);
  if (pixels[3] != 0) {
    res = -2;
    goto done;
  }
  // What's drawn in the layer is scaled to the rect.
  CGContextSetRGBFillColor(lc, 0, 0, 1, 1);
  CGContextFillRect(lc, CGRectMake(0, 0, 4, 4));
  CGContextDrawLayerInRect(c, CGRectMake(2, 2, 4, 4), layer);
  if (pixels[(3 * 8 + 3) * 4 + 2] != 255 ||
      pixels[(3 * 8 + 3) * 4 + 3] != 255 || pixels[3] != 0) {
    res = -3;
    goto done;
  }
  // y = 0 is the bottom row, which is last in memory.
  CGContextDrawLayerAtPoint(c, CGPointMake(0, 0), layer);
  if (pixels[(7 * 8 + 0) * 4 + 2] != 255 || pixels[2] == 255) {
    res = -4;
    goto done;
  }

done:
  CGLayerRelease(layer);
  CGContextRelease(c);
  CGColorSpaceRelease(rgb);
  return res;
}

// Each clip rect is symmetric top to bottom, as in test_CGContext_paths.
int test_CGContext_clip() {
  uint8_t pixels[8 * 8 * 4];
  CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
  CGContextRef c = CGBitmapContextCreate(pixels, 8, 8, 8, 8 * 4, rgb,
                                         kCGImageAlphaPremultipliedLast);
  CGRect all = CGRectMake(0, 0, 8, 8);
  int res = 0;
#define CLIP_RED(x, y) (pixels[((y) * 8 + (x)) * 4] == 255)
#define CLIP_EMPTY(x, y) (pixels[((y) * 8 + (x)) * 4 + 3] == 0)

  // One rect, undone by restoring the graphics state.
  memset(pixels, 0, sizeof(pixels));
  CGContextSetRGBFillColor(c, 1, 0, 0, 1);
  CGContextSaveGState(c);
  CGContextClipToRect(c, CGRectMake(2, 2, 4, 4));
  CGContextFillRect(c, all);
  if (!CLIP_RED(3, 3) || !CLIP_EMPTY(0, 0) || !CLIP_EMPTY(1, 3)) {
    res = -1;
    goto done;
  }
  CGContextRestoreGState(c);
  CGContextFillRect(c, all);
  if (!CLIP_RED(0, 0)) {
    res = -2;
    goto done;
  }

  // Several rects, with a gap between them.
  memset(pixels, 0, sizeof(pixels));
  CGContextSaveGState(c);
  CGRect rects[2] = {CGRectMake(0, 0, 2, 8), CGRectMake(6, 0, 2, 8)};
  CGContextClipToRects(c, rects, 2);
  CGContextFillRect(c, all);
  if (!CLIP_RED(1, 4) || !CLIP_RED(6, 4) || !CLIP_EMPTY(4, 4)) {
    res = -3;
    goto done;
  }
  CGContextRestoreGState(c);

  // Clipping again narrows the clip.
  memset(pixels, 0, sizeof(pixels));
  CGContextSaveGState(c);
  CGContextClipToRect(c, CGRectMake(0, 0, 4, 8));
  CGContextClipToRect(c, CGRectMake(2, 0, 6, 8));
  CGContextFillRect(c, all);
  if (!CLIP_RED(3, 4) || !CLIP_EMPTY(1, 4) || !CLIP_EMPTY(5, 4)) {
    res = -4;
    goto done;
  }
  CGContextRestoreGState(c);

  // The current path, and the clip's bounds in user space.
  memset(pixels, 0, sizeof(pixels));
  CGContextSaveGState(c);
  CGContextTranslateCTM(c, 1, 0);
  CGContextAddRect(c, CGRectMake(0, 2, 3, 4));
  CGContextClip(c);
  CGContextFillRect(c, all);
  CGRect box = CGContextGetClipBoundingBox(c);
  if (!CLIP_RED(2, 3) || !CLIP_EMPTY(0, 3) || !CLIP_EMPTY(5, 3) ||
      !CGRectEqualToRect(box, CGRectMake(0, 2, 3, 4))) {
    res = -5;
    goto done;
  }
  CGContextRestoreGState(c);
  box = CGContextGetClipBoundingBox(c);
  if (!CGRectEqualToRect(box, all)) {
    res = -6;
    goto done;
  }

done:
#undef CLIP_RED
#undef CLIP_EMPTY
  CGContextRelease(c);
  CGColorSpaceRelease(rgb);
  return res;
}

// Arcs go the right way round: the left half counterclockwise from the top,
// the right half clockwise, and a whole circle for 2π.
int test_CGContextAddArc() {
  uint8_t pixels[8 * 8 * 4];
  CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
  CGContextRef c = CGBitmapContextCreate(pixels, 8, 8, 8, 8 * 4, rgb,
                                         kCGImageAlphaPremultipliedLast);
  CGContextSetRGBFillColor(c, 1, 0, 0, 1);
  const float pi = 3.14159265f;
  int res = 0;
#define ARC_RED(x, y) (pixels[((y) * 8 + (x)) * 4 + 3] == 255)
  for (int i = 0; i < 3; i++) {
    memset(pixels, 0, sizeof(pixels));
    if (i < 2)
      CGContextAddArc(c, 4, 4, 3, pi / 2, 3 * pi / 2, i);
    else
      CGContextAddArc(c, 4, 4, 3, 0, 2 * pi, 0);
    CGContextFillPath(c);
    bool left = ARC_RED(2, 4), right = ARC_RED(5, 4);
    if (left != (i != 1) || right != (i != 0) || ARC_RED(0, 0)) {
      res = -1 - i;
      break;
    }
  }
#undef ARC_RED
  CGContextRelease(c);
  CGColorSpaceRelease(rgb);
  return res;
}

// An image mask is drawn in the fill colour where its samples are 0, and
// clipping to it allows drawing there.
int test_CGImageMaskCreate() {
  // 1-bit samples: 0, 1, 0, 1.
  static const uint8_t samples[1] = {0x50};
  CGDataProviderRef provider =
      CGDataProviderCreateWithData(NULL, samples, sizeof(samples), NULL);
  CGImageRef mask = CGImageMaskCreate(4, 1, 1, 1, 1, provider, NULL, false);
  CGDataProviderRelease(provider);
  uint8_t pixels[4 * 4] = {0};
  CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
  CGContextRef c = CGBitmapContextCreate(pixels, 4, 1, 8, 4 * 4, rgb,
                                         kCGImageAlphaPremultipliedLast);
  CGContextSetRGBFillColor(c, 1, 0, 0, 1);
  CGContextDrawImage(c, CGRectMake(0, 0, 4, 1), mask);
  int res = 0;
  for (int x = 0; x < 4; x++) {
    uint8_t want = (x & 1) ? 0 : 255;
    if (pixels[x * 4] != want || pixels[x * 4 + 3] != want) {
      res = -1 - x;
      break;
    }
  }
  memset(pixels, 0, sizeof(pixels));
  CGContextClipToMask(c, CGRectMake(0, 0, 4, 1), mask);
  CGContextFillRect(c, CGRectMake(0, 0, 4, 1));
  for (int x = 0; x < 4 && res == 0; x++) {
    uint8_t want = (x & 1) ? 0 : 255;
    if (pixels[x * 4] != want || pixels[x * 4 + 3] != want)
      res = -5 - x;
  }
  CGContextRelease(c);
  CGColorSpaceRelease(rgb);
  CGImageRelease(mask);
  return res;
}

#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
// UIKit's top-left origin: the top half filled is the image's first rows.
int test_UIGraphicsImageContext() {
  UIGraphicsBeginImageContext(CGSizeMake(4, 4));
  CGContextRef c = UIGraphicsGetCurrentContext();
  if (c == NULL)
    return -1;
  CGContextSetRGBFillColor(c, 1, 0, 0, 1);
  UIRectFill(CGRectMake(0, 0, 4, 2));
  UIImage *image = UIGraphicsGetImageFromCurrentImageContext();
  UIGraphicsEndImageContext();
  if (UIGraphicsGetCurrentContext() != NULL)
    return -2;
  CGImageRef cg = [image CGImage];
  if (cg == NULL || CGImageGetWidth(cg) != 4)
    return -3;
  CFDataRef data = CGDataProviderCopyData(CGImageGetDataProvider(cg));
  const uint8_t *p = CFDataGetBytePtr(data);
  int res = 0;
  if (p[0] != 255 || p[1] != 0 || p[3] != 255)
    res = -4;
  else if (p[3 * 16 + 3] != 0)
    res = -5;
  CFRelease(data);
  return res;
}
#endif

int test_NSNumber_small_ints() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSNumber *five = [NSNumber numberWithInt:5];
  [pool drain];
  // Like on iOS, small integers are shared and outlive their pool.
  if ([five intValue] != 5)
    return -1;
  pool = [NSAutoreleasePool new];
  int res = 0;
  if ([NSNumber numberWithInt:5] != five)
    res = -2;
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // macOS's tagged pointers share every small number.
  else if ([NSNumber numberWithInt:100] == [NSNumber numberWithInt:100])
    res = -3;
#endif
  [pool drain];
  return res;
}

int test_NSPropertyListSerialization() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSString *key = [NSString stringWithUTF8String:"level"];
  NSString *value = [NSString stringWithUTF8String:"2"];
  NSDictionary *dict =
      [NSDictionary dictionaryWithObjects:[NSArray arrayWithObjects:value, nil]
                                  forKeys:[NSArray arrayWithObjects:key, nil]];
  NSString *error = nil;
  int res = 0;
  for (NSUInteger fmt = 100; fmt <= 200 && res == 0; fmt += 100) {
    NSData *data = [NSPropertyListSerialization dataFromPropertyList:dict
                                                              format:fmt
                                                    errorDescription:&error];
    if (data == nil || error != nil) {
      res = -1;
    } else {
      NSUInteger format = 0;
      NSDictionary *back =
          [NSPropertyListSerialization propertyListFromData:data
                                           mutabilityOption:0
                                                     format:&format
                                           errorDescription:&error];
      if (format != fmt || ![back isEqualToDictionary:dict])
        res = -2;
    }
  }
  // OpenStep can't be written.
  if (res == 0 &&
      ([NSPropertyListSerialization dataFromPropertyList:dict
                                                  format:1
                                        errorDescription:&error] != nil ||
       error == nil))
    res = -3;
  [pool drain];
  return res;
}

int test_NSPropertyListSerialization_unsigned() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSArray *arr = [NSArray
      arrayWithObjects:[NSNumber numberWithUnsignedLongLong:5000000000ULL],
                       [NSNumber numberWithUnsignedShort:65535], nil];
  NSString *error = nil;
  NSData *data = [NSPropertyListSerialization dataFromPropertyList:arr
                                                            format:200
                                                  errorDescription:&error];
  int res = 0;
  if (data == nil) {
    res = -1;
  } else {
    NSArray *back = [NSPropertyListSerialization propertyListFromData:data
                                                     mutabilityOption:0
                                                               format:NULL
                                                     errorDescription:&error];
    if ([[back objectAtIndex:0] unsignedLongLongValue] != 5000000000ULL ||
        [[back objectAtIndex:1] intValue] != 65535)
      res = -2;
  }
  [pool drain];
  return res;
}

int test_NSPropertyListSerialization_mutable_data() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSArray *arr = [NSArray
      arrayWithObjects:[NSMutableData dataWithBytes:"ab" length:2], nil];
  NSString *error = nil;
  NSData *data = [NSPropertyListSerialization dataFromPropertyList:arr
                                                            format:200
                                                  errorDescription:&error];
  int res = 0;
  if (data == nil) {
    res = -1;
  } else {
    NSArray *back = [NSPropertyListSerialization propertyListFromData:data
                                                     mutabilityOption:0
                                                               format:NULL
                                                     errorDescription:&error];
    NSData *d = [back objectAtIndex:0];
    if ([d length] != 2 || memcmp([d bytes], "ab", 2) != 0)
      res = -2;
  }
  [pool drain];
  return res;
}

int test_NSPropertyListSerialization_old_date() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  // 1969-07-20, before both 2001 and 1970.
  NSDate *date = [NSDate dateWithTimeIntervalSinceReferenceDate:-992490140];
  NSArray *array = [NSArray arrayWithObjects:date, nil];
  int res = 0;
  NSString *error = nil;
  NSData *data = [NSPropertyListSerialization dataFromPropertyList:array
                                                            format:200
                                                  errorDescription:&error];
  NSArray *back = [NSPropertyListSerialization propertyListFromData:data
                                                   mutabilityOption:0
                                                             format:NULL
                                                   errorDescription:&error];
  if ([[back objectAtIndex:0] timeIntervalSinceReferenceDate] != -992490140)
    res = -1;
  [pool drain];
  return res;
}

#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
// Whether the top pixel of a 1x2 image is red (not blue).
static int top_is_red(UIImage *image) {
  CFDataRef data =
      CGDataProviderCopyData(CGImageGetDataProvider([image CGImage]));
  const uint8_t *p = CFDataGetBytePtr(data);
  int res = p[0] == 255 && p[2] == 0 && p[4] == 0 && p[6] == 255;
  CFRelease(data);
  return res;
}

// The first row from the top with any ink, in a 60x60 image.
static int first_inked_row(UIImage *image) {
  CFDataRef data =
      CGDataProviderCopyData(CGImageGetDataProvider([image CGImage]));
  const uint8_t *p = CFDataGetBytePtr(data);
  int row = -1;
  for (int y = 0; y < 60 && row < 0; y++) {
    for (int x = 0; x < 60; x++) {
      if (p[(y * 60 + x) * 4 + 3] != 0)
        row = y;
    }
  }
  CFRelease(data);
  return row;
}

static int draw_small_X(NSInteger adjustment, CGSize *size) {
  NSString *s = [NSString stringWithUTF8String:"X"];
  UIGraphicsBeginImageContext(CGSizeMake(60, 60));
  CGContextSetRGBFillColor(UIGraphicsGetCurrentContext(), 0, 0, 0, 1);
  *size = [s drawAtPoint:CGPointMake(0, 0)
                forWidth:60
                withFont:[UIFont systemFontOfSize:40]
                fontSize:10
           lineBreakMode:0
      baselineAdjustment:adjustment];
  UIImage *image = UIGraphicsGetImageFromCurrentImageContext();
  UIGraphicsEndImageContext();
  return first_inked_row(image);
}

int test_NSString_drawAtPoint_baselineAdjustment() {
  CGSize size;
  int none = draw_small_X(2, &size);
  // It's measured with the smaller font.
  CGSize small = [[NSString stringWithUTF8String:"X"]
      sizeWithFont:[UIFont systemFontOfSize:10]];
  if (size.height != small.height)
    return -1;
  int centers = draw_small_X(1, &size);
  int baselines = draw_small_X(0, &size);
  if (none < 0 || !(none < centers && centers < baselines))
    return -2;
  return 0;
}

int test_UITouch_copy() {
  // Some games keep touches by copying their 56 bytes (iPhone OS 2's size)
  // and then message the copies.
  UITouch *touch = [[UITouch alloc] init];
  uint32_t copy[14];
  memcpy(copy, touch, sizeof(copy));
  UITouch *c = (UITouch *)copy;
  // A new touch has no view (nor window, so no location to compare).
  int res = [c view] == nil ? 0 : -1;
  [c locationInView:nil];
  [touch release];
  return res;
}

int test_UIImage_drawAtPoint() {
  // Red on top, blue below.
  UIGraphicsBeginImageContext(CGSizeMake(1, 2));
  CGContextRef c = UIGraphicsGetCurrentContext();
  CGContextSetRGBFillColor(c, 1, 0, 0, 1);
  UIRectFill(CGRectMake(0, 0, 1, 1));
  CGContextSetRGBFillColor(c, 0, 0, 1, 1);
  UIRectFill(CGRectMake(0, 1, 1, 1));
  UIImage *image = UIGraphicsGetImageFromCurrentImageContext();
  UIGraphicsEndImageContext();
  if (!top_is_red(image))
    return -1;
  // Drawn into another context, it stays the right way up.
  UIGraphicsBeginImageContext(CGSizeMake(1, 2));
  [image drawAtPoint:CGPointMake(0, 0)];
  UIImage *copy = UIGraphicsGetImageFromCurrentImageContext();
  UIGraphicsEndImageContext();
  if (!top_is_red(copy))
    return -2;
  return 0;
}

// Red on top, blue below, as from test_UIImage_drawAtPoint.
static UIImage *red_over_blue(void) {
  UIGraphicsBeginImageContext(CGSizeMake(1, 2));
  CGContextRef c = UIGraphicsGetCurrentContext();
  CGContextSetRGBFillColor(c, 1, 0, 0, 1);
  UIRectFill(CGRectMake(0, 0, 1, 1));
  CGContextSetRGBFillColor(c, 0, 0, 1, 1);
  UIRectFill(CGRectMake(0, 1, 1, 1));
  UIImage *image = UIGraphicsGetImageFromCurrentImageContext();
  UIGraphicsEndImageContext();
  return image;
}

// Tiles start at the context's origin, and only the rect is drawn.
int test_UIImage_drawAsPatternInRect() {
  UIImage *tile = red_over_blue();
  UIGraphicsBeginImageContext(CGSizeMake(1, 4));
  [tile drawAsPatternInRect:CGRectMake(0, 1, 1, 3)];
  UIImage *image = UIGraphicsGetImageFromCurrentImageContext();
  UIGraphicsEndImageContext();
  CFDataRef data =
      CGDataProviderCopyData(CGImageGetDataProvider([image CGImage]));
  const uint8_t *p = CFDataGetBytePtr(data);
  // Rows from the top: untouched, blue, red, blue.
  int res = 0;
  if (p[3] != 0)
    res = -1;
  else if (p[6] != 255 || p[4] != 0)
    res = -2;
  else if (p[8] != 255 || p[10] != 0)
    res = -3;
  else if (p[14] != 255 || p[12] != 0)
    res = -4;
  CFRelease(data);
  return res;
}

int test_CGImageGetAlphaInfo() {
  // Files without alpha give images without alpha, as on iOS.
  UIImage *jpeg =
      [UIImage imageWithData:UIImageJPEGRepresentation(red_over_blue(), 1)];
  if (CGImageGetAlphaInfo([jpeg CGImage]) != kCGImageAlphaNoneSkipLast)
    return -1;
  UIImage *png = [UIImage imageWithData:UIImagePNGRepresentation(jpeg)];
  if (CGImageGetAlphaInfo([png CGImage]) != kCGImageAlphaPremultipliedLast)
    return -2;
  return 0;
}

int test_UIImagePNGRepresentation() {
  NSData *png = UIImagePNGRepresentation(red_over_blue());
  if ([png length] < 8 || memcmp([png bytes], "\x89PNG", 4) != 0)
    return -1;
  if (!top_is_red([UIImage imageWithData:png]))
    return -2;
  // Half-transparent red comes back the same (straight alpha in the file).
  UIGraphicsBeginImageContext(CGSizeMake(1, 1));
  CGContextSetRGBFillColor(UIGraphicsGetCurrentContext(), 1, 0, 0, 0.5);
  CGContextFillRect(UIGraphicsGetCurrentContext(), CGRectMake(0, 0, 1, 1));
  UIImage *half = UIGraphicsGetImageFromCurrentImageContext();
  UIGraphicsEndImageContext();
  UIImage *back = [UIImage imageWithData:UIImagePNGRepresentation(half)];
  CFDataRef before =
      CGDataProviderCopyData(CGImageGetDataProvider([half CGImage]));
  CFDataRef after =
      CGDataProviderCopyData(CGImageGetDataProvider([back CGImage]));
  const uint8_t *b = CFDataGetBytePtr(before);
  const uint8_t *a = CFDataGetBytePtr(after);
  int res = 0;
  for (int i = 0; i < 4; i++) {
    if (abs(a[i] - b[i]) > 1)
      res = -3;
  }
  CFRelease(before);
  CFRelease(after);
  if (UIImagePNGRepresentation(nil) != nil)
    return -4;
  return res;
}

int test_UIImageJPEGRepresentation() {
  NSData *jpeg = UIImageJPEGRepresentation(red_over_blue(), 1.0);
  if ([jpeg length] < 2 || memcmp([jpeg bytes], "\xFF\xD8", 2) != 0)
    return -1;
  UIImage *back = [UIImage imageWithData:jpeg];
  if (CGImageGetWidth([back CGImage]) != 1 ||
      CGImageGetHeight([back CGImage]) != 2)
    return -2;
  // Lossy, so only roughly red over blue.
  CFDataRef data =
      CGDataProviderCopyData(CGImageGetDataProvider([back CGImage]));
  const uint8_t *p = CFDataGetBytePtr(data);
  int res = 0;
  if (p[0] < 200 || p[2] > 60 || p[4] > 60 || p[6] < 200 || p[3] != 255)
    res = -3;
  CFRelease(data);
  if (UIImageJPEGRepresentation(nil, 0.5) != nil)
    return -4;
  return res;
}

int test_UIProgressView() {
  UIProgressView *view =
      [[UIProgressView alloc] initWithFrame:CGRectMake(0, 0, 40, 9)];
  [view setProgress:2];
  if ([view progress] != 1)
    return -1;
  [view setProgress:0.5];
  UIGraphicsBeginImageContext(CGSizeMake(40, 9));
  [view drawRect:[view bounds]];
  UIImage *image = UIGraphicsGetImageFromCurrentImageContext();
  UIGraphicsEndImageContext();
  [view release];
  CFDataRef data =
      CGDataProviderCopyData(CGImageGetDataProvider([image CGImage]));
  // The middle row: the filled half is blue, the rest is the white track.
  const uint8_t *filled = CFDataGetBytePtr(data) + (4 * 40 + 10) * 4;
  const uint8_t *empty = CFDataGetBytePtr(data) + (4 * 40 + 30) * 4;
  int res = 0;
  if (filled[2] < 200 || filled[0] > 100)
    res = -2;
  else if (empty[0] != 255 || empty[2] != 255)
    res = -3;
  CFRelease(data);
  return res;
}
#endif

// How many pixels a triangle's diagonal edge leaves partly covered.
static int triangle_edge_pixels(CGContextRef c, uint8_t *pixels) {
  memset(pixels, 0, 8 * 8 * 4);
  CGContextMoveToPoint(c, 0, 0);
  CGContextAddLineToPoint(c, 8, 0);
  CGContextAddLineToPoint(c, 0, 8);
  CGContextClosePath(c);
  CGContextFillPath(c);
  int partial = 0;
  for (int i = 0; i < 8 * 8; i++) {
    if (pixels[i * 4 + 3] != 0 && pixels[i * 4 + 3] != 255)
      partial++;
  }
  return partial;
}

int test_CGContext_shouldAntialias() {
  uint8_t pixels[8 * 8 * 4];
  CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
  CGContextRef c = CGBitmapContextCreate(pixels, 8, 8, 8, 8 * 4, rgb,
                                         kCGImageAlphaPremultipliedLast);
  CGContextSetRGBFillColor(c, 1, 0, 0, 1);
  int res = 0;
  if (triangle_edge_pixels(c, pixels) == 0)
    res = -1;
  // Part of the graphics state.
  CGContextSaveGState(c);
  CGContextSetShouldAntialias(c, false);
  if (res == 0 && triangle_edge_pixels(c, pixels) != 0)
    res = -2;
  CGContextRestoreGState(c);
  if (res == 0 && triangle_edge_pixels(c, pixels) == 0)
    res = -3;
  CGContextRelease(c);
  CGColorSpaceRelease(rgb);
  return res;
}

// A zero line width strokes one device pixel, whatever the scale.
int test_CGContext_zero_line_width() {
#ifdef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // TODO: macOS draws no pixel here. Check iPhone OS.
  return 0;
#endif
  uint8_t pixels[8 * 8 * 4];
  memset(pixels, 0, sizeof(pixels));
  CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
  CGContextRef c = CGBitmapContextCreate(pixels, 8, 8, 8, 8 * 4, rgb,
                                         kCGImageAlphaPremultipliedLast);
  CGContextSetShouldAntialias(c, false);
  CGContextScaleCTM(c, 4, 4);
  CGContextSetRGBStrokeColor(c, 1, 0, 0, 1);
  CGContextSetLineWidth(c, 0);
  CGContextBeginPath(c);
  CGContextMoveToPoint(c, 1.125, 0);
  CGContextAddLineToPoint(c, 1.125, 2);
  CGContextStrokePath(c);
  int res = 0;
  for (int x = 0; x < 8; x++)
    if ((pixels[(4 * 8 + x) * 4 + 3] != 0) != (x == 4))
      res = -1 - x;
  CGContextRelease(c);
  CGColorSpaceRelease(rgb);
  return res;
}

// Each shape is symmetric top to bottom, so the result doesn't depend on
// which way up the bitmap's rows are.
int test_CGContext_paths() {
  uint8_t pixels[8 * 8 * 4];
  CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
  CGContextRef c = CGBitmapContextCreate(pixels, 8, 8, 8, 8 * 4, rgb,
                                         kCGImageAlphaPremultipliedLast);
#define PIXEL(x, y) (&pixels[((y) * 8 + (x)) * 4])
#define IS(x, y, r, g, b, a)                                                   \
  (PIXEL(x, y)[0] == (r) && PIXEL(x, y)[1] == (g) && PIXEL(x, y)[2] == (b) &&  \
   PIXEL(x, y)[3] == (a))

  // A filled rectangle.
  memset(pixels, 0, sizeof(pixels));
  CGContextSetRGBFillColor(c, 1, 0, 0, 1);
  CGContextBeginPath(c);
  CGContextAddRect(c, CGRectMake(2, 2, 4, 4));
  CGContextFillPath(c);
  if (!IS(3, 3, 255, 0, 0, 255) || !IS(0, 0, 0, 0, 0, 0))
    return -1;

  // A filled circle.
  memset(pixels, 0, sizeof(pixels));
  CGContextSetRGBFillColor(c, 0, 1, 0, 1);
  CGContextAddEllipseInRect(c, CGRectMake(0, 0, 8, 8));
  CGContextFillPath(c);
  if (!IS(3, 3, 0, 255, 0, 255) || !IS(0, 0, 0, 0, 0, 0))
    return -2;

  // A rounded rectangle made of arcs, so round it's a circle: the corner
  // pixels are wholly outside it.
  memset(pixels, 0, sizeof(pixels));
  CGContextMoveToPoint(c, 4, 0);
  CGContextAddArcToPoint(c, 8, 0, 8, 8, 4);
  CGContextAddArcToPoint(c, 8, 8, 0, 8, 4);
  CGContextAddArcToPoint(c, 0, 8, 0, 0, 4);
  CGContextAddArcToPoint(c, 0, 0, 8, 0, 4);
  CGContextClosePath(c);
  CGContextFillPath(c);
  if (!IS(3, 3, 0, 255, 0, 255) || !IS(4, 1, 0, 255, 0, 255) ||
      !IS(0, 0, 0, 0, 0, 0))
    return -3;

  // A line two pixels wide across the middle.
  memset(pixels, 0, sizeof(pixels));
  CGContextSetRGBStrokeColor(c, 0, 0, 1, 1);
  CGContextSetLineWidth(c, 2);
  CGPoint line[] = {{0, 4}, {8, 4}};
  CGContextStrokeLineSegments(c, line, 2);
  if (!IS(4, 3, 0, 0, 255, 255) || !IS(4, 4, 0, 0, 255, 255) ||
      !IS(4, 1, 0, 0, 0, 0))
    return -4;

  // A gradient from black on the left to white on the right.
  memset(pixels, 0, sizeof(pixels));
  CGFloat components[] = {0, 0, 0, 1, 1, 1, 1, 1};
  CGGradientRef gradient =
      CGGradientCreateWithColorComponents(rgb, components, NULL, 2);
  CGContextDrawLinearGradient(c, gradient, CGPointMake(0, 4), CGPointMake(8, 4),
                              0);
  CGGradientRelease(gradient);
  if (PIXEL(0, 3)[0] > 64 || PIXEL(7, 3)[0] < 192 || PIXEL(7, 3)[3] != 255)
    return -5;

  // Clearing a rectangle.
  CGContextSetRGBFillColor(c, 1, 0, 0, 1);
  CGContextFillRect(c, CGRectMake(0, 0, 8, 8));
  CGContextSetBlendMode(c, kCGBlendModeClear);
  CGContextAddRect(c, CGRectMake(2, 2, 4, 4));
  CGContextFillPath(c);
  CGContextSetBlendMode(c, kCGBlendModeNormal);
  if (!IS(3, 3, 0, 0, 0, 0) || !IS(0, 0, 255, 0, 0, 255))
    return -7;

  // Color keeps the background's luminosity: red on white stays white.
  CGContextSetRGBFillColor(c, 1, 1, 1, 1);
  CGContextFillRect(c, CGRectMake(0, 0, 8, 8));
  CGContextSetBlendMode(c, 14); // kCGBlendModeColor
  CGContextSetRGBFillColor(c, 1, 0, 0, 1);
  CGContextFillRect(c, CGRectMake(0, 0, 8, 8));
  if (!IS(3, 3, 255, 255, 255, 255))
    return -8;
  // Luminosity takes the source's: black on red gives black.
  CGContextSetBlendMode(c, kCGBlendModeNormal);
  CGContextFillRect(c, CGRectMake(0, 0, 8, 8));
  CGContextSetBlendMode(c, 15); // kCGBlendModeLuminosity
  CGContextSetRGBFillColor(c, 0, 0, 0, 1);
  CGContextFillRect(c, CGRectMake(0, 0, 8, 8));
  CGContextSetBlendMode(c, kCGBlendModeNormal);
  if (!IS(3, 3, 0, 0, 0, 255))
    return -9;
#undef IS
#undef PIXEL

  CGContextRelease(c);
  CGColorSpaceRelease(rgb);

  CGColorRef color = CGColorCreateGenericRGB(0.25, 0.5, 0.75, 1);
  const CGFloat *rgba = CGColorGetComponents(color);
  if (CGColorGetNumberOfComponents(color) != 4 || rgba[0] != 0.25 ||
      rgba[1] != 0.5 || rgba[2] != 0.75 || rgba[3] != 1)
    return -6;
  CGColorRelease(color);
  return 0;
}

int test_NSURL_query() {
  NSURL *url = [NSURL
      URLWithString:[NSString
                        stringWithUTF8String:"http://a.com/p?x=1&y=%20#f"]];
  if (![[url query]
          isEqualToString:[NSString stringWithUTF8String:"x=1&y=%20"]])
    return -1;
  url = [NSURL URLWithString:[NSString stringWithUTF8String:"http://a.com/p"]];
  if ([url query] != nil)
    return -2;
  url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:"/tmp/a"]];
  if ([url query] != nil)
    return -3;
  return 0;
}

int test_NSString_compare_options() {
  NSString *abc = [NSString stringWithUTF8String:"abc"];
  NSString *ABC = [NSString stringWithUTF8String:"ABC"];
  if ([abc compare:ABC options:0] != NSOrderedDescending)
    return -1;
  if ([abc compare:ABC options:NSCaseInsensitiveSearch] != NSOrderedSame)
    return -2;
  // Equal but not identical: ordered literally instead.
  if ([abc compare:ABC
           options:NSCaseInsensitiveSearch | NSForcedOrderingSearch] !=
      NSOrderedDescending)
    return -3;
  if ([abc compare:abc options:NSForcedOrderingSearch] != NSOrderedSame)
    return -4;

  NSString *file10 = [NSString stringWithUTF8String:"File10"];
  NSString *file9 = [NSString stringWithUTF8String:"file9"];
  if ([file10 compare:file9
              options:NSNumericSearch | NSCaseInsensitiveSearch] !=
      NSOrderedDescending)
    return -5;

  NSString *a01 = [NSString stringWithUTF8String:"a01"];
  NSString *a1 = [NSString stringWithUTF8String:"a1"];
  if ([a01 compare:a1 options:NSNumericSearch] != NSOrderedSame)
    return -6;
  // The one with more digits is later, unlike a literal comparison.
  if ([a01 compare:a1 options:NSNumericSearch | NSForcedOrderingSearch] !=
      NSOrderedDescending)
    return -7;
  if ([a01 compare:a1 options:NSForcedOrderingSearch] != NSOrderedAscending)
    return -8;
  NSString *a01b = [NSString stringWithUTF8String:"a01b"];
  NSString *a1B = [NSString stringWithUTF8String:"a1B"];
  if ([a01b compare:a1B
            options:NSNumericSearch | NSCaseInsensitiveSearch |
                    NSForcedOrderingSearch] != NSOrderedDescending)
    return -9;
  if ([a01b compare:a1B
            options:NSCaseInsensitiveSearch | NSForcedOrderingSearch] !=
      NSOrderedAscending)
    return -10;
  return 0;
}

int test_NSString_pathWithComponents() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  // Absolute path
  NSArray *components =
      [NSArray arrayWithObjects:[NSString stringWithUTF8String:"/"],
                                [NSString stringWithUTF8String:"a"],
                                [NSString stringWithUTF8String:"b"], nil];
  NSString *res = [NSString pathWithComponents:components];
  NSString *expected = [NSString stringWithUTF8String:"/a/b"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -1;
  }

  // Relative path
  components =
      [NSArray arrayWithObjects:[NSString stringWithUTF8String:"a"],
                                [NSString stringWithUTF8String:"b"], nil];
  res = [NSString pathWithComponents:components];
  expected = [NSString stringWithUTF8String:"a/b"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -2;
  }

  // No redundant slashes
  components =
      [NSArray arrayWithObjects:[NSString stringWithUTF8String:"a/"],
                                [NSString stringWithUTF8String:"/b"], nil];
  res = [NSString pathWithComponents:components];
  expected = [NSString stringWithUTF8String:"a/b"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -3;
  }

  // Single component
  components =
      [NSArray arrayWithObjects:[NSString stringWithUTF8String:"a"], nil];
  res = [NSString pathWithComponents:components];
  expected = [NSString stringWithUTF8String:"a"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -4;
  }

  // Empty array
  components = [NSArray array];
  res = [NSString pathWithComponents:components];
  expected = [NSString stringWithUTF8String:""];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -5;
  }

  // Empty strings inside components
  components =
      [NSArray arrayWithObjects:[NSString stringWithUTF8String:"a"],
                                [NSString stringWithUTF8String:""],
                                [NSString stringWithUTF8String:""],
                                [NSString stringWithUTF8String:"b"], nil];
  res = [NSString pathWithComponents:components];
  expected = [NSString stringWithUTF8String:"a/b"];
  if (![res isEqualToString:expected]) {
    [pool drain];
    return -6;
  }

  [pool drain];
  return 0;
}

int test_strptime() {
  struct tm tm;
  memset(&tm, 0, sizeof(struct tm));
  char *res = strptime("12:34:56,", "%H:%M:%S,", &tm);
  if (res == NULL || *res != '\0') {
    return -1;
  }
  if (tm.tm_hour != 12 || tm.tm_min != 34 || tm.tm_sec != 56) {
    return -2;
  }

  memset(&tm, 0, sizeof(struct tm));
  res = strptime("01:02:03,", "%H:%M:%S,", &tm);
  if (res == NULL || *res != '\0') {
    return -3;
  }
  if (tm.tm_hour != 1 || tm.tm_min != 2 || tm.tm_sec != 3) {
    return -4;
  }

  memset(&tm, 0, sizeof(struct tm));
  res = strptime("invalid", "%H:%M:%S,", &tm);
  if (res != NULL) {
    return -5;
  }

  memset(&tm, 0, sizeof(struct tm));
  res = strptime("12:34:56,extra", "%H:%M:%S,", &tm);
  if (res == NULL || strcmp(res, "extra") != 0) {
    return -6;
  }
  if (tm.tm_hour != 12 || tm.tm_min != 34 || tm.tm_sec != 56) {
    return -7;
  }

  memset(&tm, 0, sizeof(struct tm));
  res = strptime("12   :34: 56", "%H : %M : %S", &tm);
  if (res == NULL || *res != '\0') {
    return -8;
  }
  if (tm.tm_hour != 12 || tm.tm_min != 34 || tm.tm_sec != 56) {
    return -9;
  }

  memset(&tm, 0, sizeof(struct tm));
  res = strptime("12:34:56", "%H :%M :%S", &tm);
  if (res == NULL || *res != '\0') {
    return -10;
  }
  if (tm.tm_hour != 12 || tm.tm_min != 34 || tm.tm_sec != 56) {
    return -11;
  }

  memset(&tm, 0, sizeof(struct tm));
  res = strptime("12\t\n :34\f:56", "%H :%M :%S", &tm);
  if (res == NULL || *res != '\0') {
    return -12;
  }
  if (tm.tm_hour != 12 || tm.tm_min != 34 || tm.tm_sec != 56) {
    return -13;
  }

  memset(&tm, 0, sizeof(struct tm));
  res = strptime("  12:34:56  ", " %H:%M:%S ", &tm);
  if (res == NULL || *res != '\0') {
    return -14;
  }
  if (tm.tm_hour != 12 || tm.tm_min != 34 || tm.tm_sec != 56) {
    return -15;
  }

  memset(&tm, 0, sizeof(struct tm));
  res = strptime("XX:34:56", "%H:%M:%S", &tm);
  if (res != NULL) {
    return -16;
  }

  memset(&tm, 0, sizeof(struct tm));
  res = strptime("12:XX:56", "%H:%M:%S", &tm);
  if (res != NULL) {
    return -17;
  }

  memset(&tm, 0, sizeof(struct tm));
  res = strptime("12:34:XX", "%H:%M:%S", &tm);
  if (res != NULL) {
    return -18;
  }

  memset(&tm, 0, sizeof(struct tm));
  res = strptime("10\r\n", "%H:%M:%S,", &tm);
  if (res != NULL) {
    return -19;
  }

  return 0;
}

int test_uname() {
  struct utsname name;
  memset(&name, 0xff, sizeof(name));
  if (uname(&name) != 0 || strcmp(name.sysname, "Darwin") != 0) {
    return -1;
  }
  // Same as sysctlbyname("hw.machine").
  char machine[32];
  size_t len = sizeof(machine);
  if (sysctlbyname("hw.machine", machine, &len, NULL, 0) != 0 ||
      strcmp(name.machine, machine) != 0) {
    return -2;
  }
  // The same name from uname, gethostname and sysctlbyname.
  char host[64], host2[64];
  len = sizeof(host2);
  if (gethostname(host, sizeof(host)) != 0 ||
      sysctlbyname("kern.hostname", host2, &len, NULL, 0) != 0 ||
      strcmp(name.nodename, host) != 0 || strcmp(host, host2) != 0) {
    return -2;
  }
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // An ARM CPU has no x86 features.
  int has_sse2 = 0;
  len = sizeof(has_sse2);
  if (sysctlbyname("hw.optional.sse2", &has_sse2, &len, NULL, 0) != -1 ||
      errno != ENOENT) {
    return -3;
  }
#endif
  // One CPU, all of it active.
  int ncpu = 0, activecpu = 0;
  len = sizeof(ncpu);
  if (sysctlbyname("hw.ncpu", &ncpu, &len, NULL, 0) != 0 ||
      sysctlbyname("hw.activecpu", &activecpu, &len, NULL, 0) != 0 ||
      ncpu < 1 || activecpu != ncpu) {
    return -4;
  }
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // An iPhone's ARM11 caches, not the Mac's.
  int line = 0, mib[2] = {CTL_HW, HW_CACHELINE}, line2 = 0;
  len = sizeof(line);
  if (sysctlbyname("hw.cachelinesize", &line, &len, NULL, 0) != 0 ||
      sysctl(mib, 2, &line2, &len, NULL, 0) != 0 || line != 32 ||
      line2 != line) {
    return -5;
  }
  int l1d = 0;
  mib[1] = HW_L1DCACHESIZE;
  if (sysctl(mib, 2, &l1d, &len, NULL, 0) != 0 || l1d != 16384) {
    return -6;
  }
  // No L2 cache.
  int l2 = 0;
  if (sysctlbyname("hw.l2cachesize", &l2, &len, NULL, 0) != -1 ||
      errno != EINVAL) {
    return -7;
  }
  unsigned long long sizes[10] = {0};
  len = sizeof(sizes);
  if (sysctlbyname("hw.cachesize", sizes, &len, NULL, 0) != 0 ||
      len != sizeof(sizes) || sizes[1] != 16384 || sizes[2] != 0) {
    return -8;
  }
#endif
  return 0;
}

// The native macOS build doesn't link AudioToolbox.
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
static void test_AudioQueue_callback(void *user_data, AudioQueueRef queue,
                                     AudioQueueBufferRef buffer) {}

int test_AudioQueueGetCurrentTime() {
  AudioStreamBasicDescription format = {
      .mSampleRate = 44100,
      .mFormatID = kAudioFormatLinearPCM,
      .mFormatFlags =
          kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
      .mBytesPerPacket = 4,
      .mFramesPerPacket = 1,
      .mBytesPerFrame = 4,
      .mChannelsPerFrame = 2,
      .mBitsPerChannel = 16,
  };
  AudioQueueRef queue = NULL;
  if (AudioQueueNewOutput(&format, test_AudioQueue_callback, NULL, NULL, NULL,
                          0, &queue) != 0) {
    return -1;
  }
  AudioQueueTimelineRef timeline = NULL;
  if (AudioQueueCreateTimeline(queue, &timeline) != 0 || timeline == NULL) {
    return -2;
  }
  AudioTimeStamp time;
  Boolean discontinuity = 1;
  // There's no current time until the queue has been started.
  if (AudioQueueGetCurrentTime(queue, timeline, &time, &discontinuity) !=
      kAudioQueueErr_InvalidRunState) {
    return -3;
  }
  if (AudioQueueDisposeTimeline(queue, timeline) != 0) {
    return -4;
  }
  if (AudioQueueDispose(queue, 1) != 0) {
    return -5;
  }
  return 0;
}
#endif

int test_NSString_initWithData_nil() {
  // As on iOS: an empty string, not nil.
  NSString *str = [[NSString alloc] initWithData:nil encoding:4];
  int res = 0;
  if (str == nil || [str length] != 0 || strcmp([str UTF8String], "") != 0)
    res = -1;
  [str release];
  return res;
}

static void *CFRunLoopSource_thread(void *result) {
  CFRunLoopSourceContext context;
  memset(&context, 0, sizeof(context));
  CFRunLoopSourceRef source = CFRunLoopSourceCreate(NULL, 0, &context);
  if (source == NULL) {
    *(int *)result = -1;
    return NULL;
  }
  // As ASIHTTPRequest's network thread does, so its run loop keeps running.
  CFRunLoopRef loop = CFRunLoopGetCurrent();
  CFRunLoopAddSource(loop, source, kCFRunLoopDefaultMode);
  CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.01, false);
  CFRunLoopRemoveSource(loop, source, kCFRunLoopDefaultMode);
  CFRelease(source);
  *(int *)result = 0;
  return NULL;
}

int test_CFRunLoopSource() {
  int result = -2;
  pthread_t thread;
  pthread_create(&thread, NULL, CFRunLoopSource_thread, &result);
  pthread_join(thread, NULL);
  return result;
}

int test_NSString_dataUsingEncoding() {
  unsigned short chars[] = {'h', 0xe9};
  NSString *str = [[NSString alloc] initWithCharactersNoCopy:chars
                                                      length:2
                                                freeWhenDone:NO];
  int res = 0;
  // UTF-16LE: no byte order mark, no terminator in the length.
  NSData *data = [str dataUsingEncoding:0x94000100 allowLossyConversion:YES];
  if ([data length] != 4 || memcmp([data bytes], "h\0\xe9\0", 4) != 0)
    res = -1;
  // Plain UTF-16: a byte order mark first.
  data = [str dataUsingEncoding:10 allowLossyConversion:NO];
  if ([data length] != 6 || memcmp([data bytes], "\xff\xfeh\0\xe9\0", 6))
    res = -2;
  data = [str dataUsingEncoding:4 allowLossyConversion:NO];
  if ([data length] != 3 || memcmp([data bytes], "h\xc3\xa9", 3) != 0)
    res = -3;
  // ASCII can't hold the e acute: nil, or '?' if lossy.
  if ([str dataUsingEncoding:1 allowLossyConversion:NO] != nil)
    res = -4;
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // TODO: macOS gives something else here. Check iPhone OS.
  data = [str dataUsingEncoding:1 allowLossyConversion:YES];
  if ([data length] != 2 || memcmp([data bytes], "h?", 2) != 0)
    res = -5;
#endif
  [str release];
  return res;
}

int test_NSString_initWithCharactersNoCopy() {
  unsigned short *chars = malloc(4);
  chars[0] = 'h';
  chars[1] = 0x3042;
  NSString *str = [[NSString alloc] initWithCharactersNoCopy:chars
                                                      length:2
                                                freeWhenDone:YES];
  int res = 0;
  if ([str length] != 2 || [str characterAtIndex:0] != 'h' ||
      [str characterAtIndex:1] != 0x3042)
    res = -1;
  [str release];
  return res;
}

int test_NSString_initWithCString_ShiftJIS() {
  // "a" then HIRAGANA LETTER A (U+3042) in Shift-JIS.
  NSString *str = [[NSString alloc] initWithCString:"a\x82\xa0" encoding:8];
  int res = 0;
  if (str == nil || [str length] != 2 || [str characterAtIndex:1] != 0x3042)
    res = -1;
  [str release];
  return res;
}

int test_CGFontCreateWithFontName() {
  NSString *name = [NSString stringWithUTF8String:"Helvetica-Bold"];
  CGFontRef font = CGFontCreateWithFontName((CFStringRef)name);
  if (font == NULL)
    return -1;
  int em = CGFontGetUnitsPerEm(font);
  int cap = CGFontGetCapHeight(font);
  int res = em > 0 && cap > 0 && cap < em ? 0 : -2;
  CFStringRef full = CGFontCopyFullName(font);
  CFStringRef ps = CGFontCopyPostScriptName(font);
  if (res == 0 &&
      (full == NULL || ps == NULL || [(NSString *)full length] == 0 ||
       [(NSString *)ps length] == 0))
    res = -3;
  if (full)
    CFRelease(full);
  if (ps)
    CFRelease(ps);
  CGFontRelease(font);
  return res;
}

// Drawing glyphs moves the text position on by their advances.
int test_CGContextGetTextPosition() {
  uint8_t pixels[8 * 8 * 4];
  CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
  CGContextRef c = CGBitmapContextCreate(pixels, 8, 8, 8, 8 * 4, rgb,
                                         kCGImageAlphaPremultipliedLast);
  NSString *name = [NSString stringWithUTF8String:"Helvetica"];
  CGFontRef font = CGFontCreateWithFontName((CFStringRef)name);
  CGContextSetFont(c, font);
  CGContextSetFontSize(c, 10);
  int res = 0;
  CGContextSetTextPosition(c, 3, 4);
  CGPoint p = CGContextGetTextPosition(c);
  if (p.x != 3 || p.y != 4)
    res = -1;
  CGGlyph glyphs[2] = {36, 37};
  CGContextShowGlyphsAtPoint(c, 1, 2, glyphs, 2);
  p = CGContextGetTextPosition(c);
  float one = p.x - 1;
  if (res == 0 && (one <= 0 || p.y != 2))
    res = -2;
  // The advance goes through the text matrix.
  CGContextSetTextMatrix(c, CGAffineTransformMakeScale(2, 2));
  CGContextShowGlyphsAtPoint(c, 1, 2, glyphs, 2);
  p = CGContextGetTextPosition(c);
  if (res == 0 && (fabs(p.x - 1 - 2 * one) > 0.001 || p.y != 2))
    res = -3;
  // CGContextShowGlyphs draws at, and moves on, the text position.
  CGContextSetTextMatrix(c, CGAffineTransformIdentity);
  CGContextSetTextPosition(c, 5, 6);
  CGContextShowGlyphs(c, glyphs, 2);
  p = CGContextGetTextPosition(c);
  if (res == 0 && (fabs(p.x - 5 - one) > 0.001 || p.y != 6))
    res = -4;
  CGFontRelease(font);
  CGContextRelease(c);
  CGColorSpaceRelease(rgb);
  return res;
}

int test_asctime() {
  time_t t = 1764175980; // 2025-11-26 16:53:00 UTC, a Wednesday
  if (strcmp(asctime(gmtime(&t)), "Wed Nov 26 16:53:00 2025\n") != 0)
    return -1;
  t = 0;
  if (strcmp(asctime(gmtime(&t)), "Thu Jan  1 00:00:00 1970\n") != 0)
    return -2;
  return 0;
}

int test_strftime() {
  struct tm tm;
  char buf[64];
  memset(&tm, 0, sizeof(struct tm));
  tm.tm_mon = 0; // January
  tm.tm_mday = 31;
  tm.tm_hour = 12;
  tm.tm_min = 34;

  size_t res = strftime(buf, sizeof(buf), "%m/%d     %H:%M", &tm);
  if (res == 0) {
    return -1;
  }
  if (strcmp(buf, "01/31     12:34") != 0) {
    return -2;
  }

  memset(&tm, 0, sizeof(struct tm));
  tm.tm_mon = 10; // November
  tm.tm_mday = 5;
  tm.tm_hour = 9;
  tm.tm_min = 7;

  res = strftime(buf, sizeof(buf), "%m/%d     %H:%M", &tm);
  if (res == 0) {
    return -3;
  }
  if (strcmp(buf, "11/05     09:07") != 0) {
    return -4;
  }

  // macOS treats the unsupported '#' conversion literally, dropping the '%'.
  res = strftime(buf, sizeof(buf), "%#c", &tm);
  if (res != 2) {
    return -5;
  }
  if (strcmp(buf, "#c") != 0) {
    return -6;
  }

  memset(&tm, 0, sizeof(struct tm));
  tm.tm_year = 2026 - 1900;

  // The formatted year and its terminator fit exactly.
  res = strftime(buf, 5, "%Y", &tm);
  if (res != 4) {
    return -7;
  }
  if (strcmp(buf, "2026") != 0) {
    return -8;
  }

  // Insufficient space must return zero, including when only the NUL won't fit.
  res = strftime(buf, 4, "%Y", &tm);
  if (res != 0) {
    return -9;
  }
  res = strftime(buf, 1, "%Y", &tm);
  if (res != 0) {
    return -10;
  }

  return 0;
}

int test_wcsftime() {
  struct tm tm;
  wchar_t buf[5];
  memset(&tm, 0, sizeof(struct tm));
  tm.tm_year = 2026 - 1900;

  // The formatted year and its terminator fit exactly.
  size_t res = wcsftime(buf, sizeof(buf) / sizeof(buf[0]), L"%Y", &tm);
  if (res != 4) {
    return -1;
  }
  if (wcscmp(buf, L"2026") != 0) {
    return -2;
  }

  // Insufficient space must return zero, including when only the NUL won't fit.
  res = wcsftime(buf, 4, L"%Y", &tm);
  if (res != 0) {
    return -3;
  }
  res = wcsftime(buf, 1, L"%Y", &tm);
  if (res != 0) {
    return -4;
  }

  return 0;
}

@interface InvocationTarget : NSObject {
@public
  id receivedValue;
  const char *cstringValue;
  int intValue;
  SEL selValue;
  short shortValue;
  char charValue;
  long long longLongValue;
  double doubleValue;
}
- (void)storeValue:(id)value;
- (void)clearValue;
- (void)storeCString:(const char *)str;
- (void)storeIntPtr:(int *)ptr;
- (void)storeSel:(SEL)sel
           short:(short)h
            char:(char)c
        longLong:(long long)q
          double:(double)d;
@end

@implementation InvocationTarget
- (void)storeValue:(id)value {
  receivedValue = value;
}
- (void)clearValue {
  receivedValue = nil;
}
- (void)storeCString:(const char *)str {
  cstringValue = str;
}
- (void)storeIntPtr:(int *)ptr {
  intValue = *ptr;
}
- (void)storeSel:(SEL)sel
           short:(short)h
            char:(char)c
        longLong:(long long)q
          double:(double)d {
  selValue = sel;
  shortValue = h;
  charValue = c;
  longLongValue = q;
  doubleValue = d;
}
@end

static BOOL g_deallocTrackerDidDealloc = NO;

@interface DeallocTracker : NSObject
@end

@implementation DeallocTracker
- (void)dealloc {
  g_deallocTrackerDidDealloc = YES;
  [super dealloc];
}
@end

int test_NSMethodSignature() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  // "v12@0:4@8" = void return, 3 args: self(@), _cmd(:), one id(@)
  NSMethodSignature *sig =
      [NSMethodSignature signatureWithObjCTypes:"v12@0:4@8"];

  if ([sig numberOfArguments] != 3) {
    [pool drain];
    return -1;
  }

  // methodReturnType should be "v"
  if (strcmp([sig methodReturnType], "v") != 0) {
    [pool drain];
    return -2;
  }

  // arg 0 = "@" (self)
  if (strcmp([sig getArgumentTypeAtIndex:0], "@") != 0) {
    [pool drain];
    return -3;
  }

  // arg 1 = ":" (SEL)
  if (strcmp([sig getArgumentTypeAtIndex:1], ":") != 0) {
    [pool drain];
    return -4;
  }

  // arg 2 = "@" (id argument)
  if (strcmp([sig getArgumentTypeAtIndex:2], "@") != 0) {
    [pool drain];
    return -5;
  }

  // "v8@0:4" = void return, 2 args: self, _cmd (no extra args)
  NSMethodSignature *sig2 = [NSMethodSignature signatureWithObjCTypes:"v8@0:4"];
  if ([sig2 numberOfArguments] != 2) {
    [pool drain];
    return -6;
  }
  if (strcmp([sig2 methodReturnType], "v") != 0) {
    [pool drain];
    return -7;
  }

  // "v12@0:4^i8" = void return, 3 args: self(@), _cmd(:), pointer-to-int(^i)
  NSMethodSignature *sig3 =
      [NSMethodSignature signatureWithObjCTypes:"v12@0:4^i8"];
  if ([sig3 numberOfArguments] != 3) {
    [pool drain];
    return -8;
  }
  if (strcmp([sig3 methodReturnType], "v") != 0) {
    [pool drain];
    return -9;
  }
  if (strcmp([sig3 getArgumentTypeAtIndex:2], "^i") != 0) {
    [pool drain];
    return -10;
  }

  [pool drain];
  return 0;
}

int test_NSInvocation() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  InvocationTarget *target = [InvocationTarget new];
  NSMethodSignature *sig =
      [NSMethodSignature signatureWithObjCTypes:"v12@0:4@8"];
  NSInvocation *inv = [NSInvocation invocationWithMethodSignature:sig];

  [inv setTarget:target];
  SEL sel = NSSelectorFromString([NSString stringWithUTF8String:"storeValue:"]);
  [inv setSelector:sel];

  // setArgument:atIndex: takes a pointer to the argument value
  NSObject *val = [NSObject new];
  [inv setArgument:&val atIndex:2];
  [inv invoke];

  if (target->receivedValue != val) {
    [pool drain];
    return -1;
  }

  [pool drain];
  return 0;
}

int test_NSTimer_invocation() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  InvocationTarget *target = [[InvocationTarget new] autorelease];
  SEL sel = NSSelectorFromString([NSString stringWithUTF8String:"storeValue:"]);
  NSInvocation *inv = [NSInvocation
      invocationWithMethodSignature:[target methodSignatureForSelector:sel]];
  [inv setTarget:target];
  [inv setSelector:sel];
  NSObject *val = [[NSObject new] autorelease];
  [inv setArgument:&val atIndex:2];
  NSTimer *timer = [NSTimer scheduledTimerWithTimeInterval:60
                                                invocation:inv
                                                   repeats:YES];
  [timer fire];
  int res = target->receivedValue == val ? 0 : -1;
  if (res == 0 && ![timer isValid])
    res = -2;
  [timer invalidate];
  [pool drain];
  return res;
}

int test_NSInvocation_scalarArguments() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  InvocationTarget *target = [InvocationTarget new];
  SEL sel = NSSelectorFromString(
      [NSString stringWithUTF8String:"storeSel:short:char:longLong:double:"]);
  NSMethodSignature *sig = [target methodSignatureForSelector:sel];
  NSInvocation *inv = [NSInvocation invocationWithMethodSignature:sig];
  [inv setTarget:target];
  [inv setSelector:sel];

  SEL selArg = NSSelectorFromString([NSString stringWithUTF8String:"self"]);
  short h = -300;
  char c = -5;
  long long q = 0x123456789LL;
  double d = 2.5;
  [inv setArgument:&selArg atIndex:2];
  [inv setArgument:&h atIndex:3];
  [inv setArgument:&c atIndex:4];
  [inv setArgument:&q atIndex:5];
  [inv setArgument:&d atIndex:6];
  [inv invoke];

  int res = 0;
  if (target->selValue != selArg)
    res = -1;
  else if (target->shortValue != -300 || target->charValue != -5)
    res = -2;
  else if (target->longLongValue != 0x123456789LL)
    res = -3;
  else if (target->doubleValue != 2.5)
    res = -4;
  [target release];
  [pool drain];
  return res;
}

int test_NSInvocationOperation_invocation() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  InvocationTarget *target = [InvocationTarget new];
  SEL sel = NSSelectorFromString([NSString stringWithUTF8String:"storeValue:"]);
  NSInvocation *inv = [NSInvocation
      invocationWithMethodSignature:[target methodSignatureForSelector:sel]];
  [inv setTarget:target];
  [inv setSelector:sel];
  NSObject *val = [NSObject new];
  [inv setArgument:&val atIndex:2];
  NSUInteger before = [val retainCount];

  // The operation keeps the arguments alive until it runs.
  NSInvocationOperation *op =
      [[NSInvocationOperation alloc] initWithInvocation:inv];
  NSUInteger retained = [val retainCount];
  int res = 0;
  if (retained <= before)
    res = -3;
  // Retaining them again does nothing.
  [inv retainArguments];
  if (res == 0 && [val retainCount] != retained)
    res = -4;
  [op start];
  if (res == 0 && ![op isFinished])
    res = -1;
  else if (res == 0 && target->receivedValue != val)
    res = -2;
  [op release];
  [val release];
  [target release];
  [pool drain];
  return res;
}

int test_NSInvocation_invokeWithTarget() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  InvocationTarget *target1 = [InvocationTarget new];
  InvocationTarget *target2 = [InvocationTarget new];
  NSMethodSignature *sig =
      [NSMethodSignature signatureWithObjCTypes:"v12@0:4@8"];
  NSInvocation *inv = [NSInvocation invocationWithMethodSignature:sig];

  [inv setTarget:target1];
  SEL sel = NSSelectorFromString([NSString stringWithUTF8String:"storeValue:"]);
  [inv setSelector:sel];

  NSObject *val = [NSObject new];
  [inv setArgument:&val atIndex:2];

  // invokeWithTarget: should use target2, not target1
  [inv invokeWithTarget:target2];

  if (target2->receivedValue != val) {
    [pool drain];
    return -1;
  }

  [pool drain];
  return 0;
}

int test_NSInvocation_retainArguments() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  // Test 1: object argument is retained by the invocation.
  {
    InvocationTarget *target = [InvocationTarget new];
    NSMethodSignature *sig =
        [NSMethodSignature signatureWithObjCTypes:"v12@0:4@8"];
    NSInvocation *inv = [NSInvocation invocationWithMethodSignature:sig];
    [inv setTarget:target];
    SEL sel =
        NSSelectorFromString([NSString stringWithUTF8String:"storeValue:"]);
    [inv setSelector:sel];

    NSObject *val = [[NSObject alloc] init]; // retainCount = 1
    NSUInteger before = [val retainCount];
    [inv setArgument:&val atIndex:2];
    [inv retainArguments]; // invocation must retain val
    if ([val retainCount] != before + 1) {
      [pool drain];
      return -1;
    }
    // Invoke still works; val is alive because the invocation holds it.
    [inv invoke];
    if (target->receivedValue != val) {
      [pool drain];
      return -2;
    }
    [val release]; // balance our alloc; invocation still holds one ref
  }

  // Test 2: C string argument is copied so the invocation owns the bytes.
  {
    InvocationTarget *target = [InvocationTarget new];
    // "v12@0:4*8" = void, self(@), _cmd(:), const char *(*)
    NSMethodSignature *sig =
        [NSMethodSignature signatureWithObjCTypes:"v12@0:4*8"];
    NSInvocation *inv = [NSInvocation invocationWithMethodSignature:sig];
    [inv setTarget:target];
    SEL sel =
        NSSelectorFromString([NSString stringWithUTF8String:"storeCString:"]);
    [inv setSelector:sel];

    char buf[16];
    strcpy(buf, "hello");
    const char *ptr = buf;
    [inv setArgument:&ptr atIndex:2];
    [inv retainArguments]; // must copy "hello" into invocation-owned memory

    // Overwrite original buffer; invocation must pass its copy, not buf.
    strcpy(buf, "world");

    [inv invoke];
    if (strcmp(target->cstringValue, "hello") != 0) {
      [pool drain];
      return -3;
    }
  }

  // Test 3: invocation keeps @ arg alive after caller drops its reference.
  {
    InvocationTarget *target = [InvocationTarget new];
    NSMethodSignature *sig =
        [NSMethodSignature signatureWithObjCTypes:"v12@0:4@8"];
    NSInvocation *inv = [NSInvocation invocationWithMethodSignature:sig];
    [inv setTarget:target];
    SEL sel =
        NSSelectorFromString([NSString stringWithUTF8String:"storeValue:"]);
    [inv setSelector:sel];

    g_deallocTrackerDidDealloc = NO;
    DeallocTracker *val = [[DeallocTracker alloc] init];
    DeallocTracker *weakVal = val; // un-retained alias
    [inv setArgument:&val atIndex:2];
    [inv retainArguments]; // invocation owns its own reference now
    [val release];         // caller drops its reference
    val = nil;

    // Without the invocation's retain, val would now be deallocated.
    if (g_deallocTrackerDidDealloc) {
      [pool drain];
      return -4;
    }
    [inv invoke];
    if (target->receivedValue != weakVal) {
      [pool drain];
      return -5;
    }
    if (g_deallocTrackerDidDealloc) {
      [pool drain];
      return -6;
    }
  }

  [pool drain];
  return 0;
}

int test_NSInvocation_pointer() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  InvocationTarget *target = [InvocationTarget new];
  // "v12@0:4^i8" = void, self(@), _cmd(:), int *(^i)
  NSMethodSignature *sig =
      [NSMethodSignature signatureWithObjCTypes:"v12@0:4^i8"];
  NSInvocation *inv = [NSInvocation invocationWithMethodSignature:sig];

  [inv setTarget:target];
  SEL sel =
      NSSelectorFromString([NSString stringWithUTF8String:"storeIntPtr:"]);
  [inv setSelector:sel];

  int x = 42;
  int *ptr = &x;
  [inv setArgument:&ptr atIndex:2];
  [inv invoke];

  if (target->intValue != 42) {
    [pool drain];
    return -1;
  }

  [pool drain];
  return 0;
}

@interface CharBufferObject : NSObject {
@public
  char *buffer;
  NSUInteger length;

  char *badKeyBuffer;
  NSUInteger badKeyLength;
}
@end

@implementation CharBufferObject
- (instancetype)initWithBytes:(const char *)b length:(NSUInteger)l {
  self = [super init];
  length = l;
  buffer = b;
  badKeyLength = -1;
  badKeyBuffer = b;
  return self;
}

- (void)dealloc {
  free(buffer);
}

- (void)encodeWithCoder:(NSCoder *)coder {
  [coder encodeBytes:buffer
              length:length
              forKey:[NSString stringWithUTF8String:"buffer"]];
}

- (instancetype)initWithCoder:(NSCoder *)coder {
  self = [super init];
  char *temp_buffer =
      [coder decodeBytesForKey:[NSString stringWithUTF8String:"buffer"]
                returnedLength:&length];
  buffer = malloc(length);
  memcpy(buffer, temp_buffer, length);

  badKeyBuffer =
      [coder decodeBytesForKey:[NSString stringWithUTF8String:"badKey"]
                returnedLength:&badKeyLength];

  return self;
}
@end

// Set if a keyed coder says it doesn't allow keyed coding.
static int g_coder_not_keyed = 0;

@interface IntCoderObject : NSObject {
@public
  int value;
}
@end

@implementation IntCoderObject
- (instancetype)initWithValue:(int)v {
  self = [super init];
  value = v;
  return self;
}

- (void)encodeWithCoder:(NSCoder *)coder {
  if (![coder allowsKeyedCoding])
    g_coder_not_keyed = 1;
  [coder encodeInt:value forKey:[NSString stringWithUTF8String:"value"]];
}

- (instancetype)initWithCoder:(NSCoder *)coder {
  self = [super init];
  if (![coder allowsKeyedCoding])
    g_coder_not_keyed = 1;
  value = [coder decodeIntForKey:[NSString stringWithUTF8String:"value"]];
  return self;
}
@end

int test_NSKeyedArchiver_encodeIntForKey() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  int values[] = {12345, 0, -1, -12345, 0x7FFFFFFF, -0x80000000};
  int count = sizeof(values) / sizeof(int);

  for (int i = 0; i < count; i++) {
    IntCoderObject *obj = [[IntCoderObject alloc] initWithValue:values[i]];
    NSData *archivedData = [NSKeyedArchiver archivedDataWithRootObject:obj];
    IntCoderObject *unarchivedObj =
        [NSKeyedUnarchiver unarchiveObjectWithData:archivedData];

    if (unarchivedObj->value != values[i]) {
      [pool drain];
      return -(i + 1);
    }
  }

  [pool drain];
  return g_coder_not_keyed ? -10 : 0;
}

int test_NSKeyedArchiver_NSDate() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSDate *date = [NSDate dateWithTimeIntervalSinceReferenceDate:123456.75];
  NSData *data = [NSKeyedArchiver archivedDataWithRootObject:date];
  NSDate *copy = [NSKeyedUnarchiver unarchiveObjectWithData:data];
  int res = [copy timeIntervalSinceReferenceDate] == 123456.75 ? 0 : -1;
  [pool drain];
  return res;
}

// Data inside an array is archived and comes back with the same bytes.
int test_NSKeyedArchiver_NSData() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  const char bytes[] = {1, 2, 3, 0, 4};
  NSData *data = [NSData dataWithBytes:bytes length:sizeof(bytes)];
  NSArray *array = [NSArray arrayWithObject:data];
  NSData *archive = [NSKeyedArchiver archivedDataWithRootObject:array];
  NSArray *copy = [NSKeyedUnarchiver unarchiveObjectWithData:archive];
  int res = [[copy objectAtIndex:0] isEqualToData:data] ? 0 : -1;
  [pool drain];
  return res;
}

int test_NSKeyedArchiver_NSKeyedUnarchiver() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  char buffer[100];
  for (char i = 0; i < 100; i++) {
    buffer[i] = i;
  }
  CharBufferObject *obj = [[CharBufferObject alloc] initWithBytes:buffer
                                                           length:100];
  NSData *archivedData = [NSKeyedArchiver archivedDataWithRootObject:obj];
  CharBufferObject *unarchivedObj =
      [NSKeyedUnarchiver unarchiveObjectWithData:archivedData];
  if (unarchivedObj->length != obj->length) {
    return -1;
  }
  if (memcmp(unarchivedObj->buffer, obj->buffer, 100) != 0) {
    return -2;
  }
  if (unarchivedObj->badKeyLength != 0) {
    return -3;
  }
  if (unarchivedObj->badKeyBuffer != NULL) {
    return -4;
  }
  [pool drain];
  return 0;
}

int test_NSKeyedArchiver_NSDictionary_of_NSArray_of_NSStrings() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  NSArray *fruits =
      [NSArray arrayWithObjects:[NSString stringWithUTF8String:"apple"],
                                [NSString stringWithUTF8String:"banana"],
                                [NSString stringWithUTF8String:"cherry"], nil];
  NSArray *colors =
      [NSArray arrayWithObjects:[NSString stringWithUTF8String:"red"],
                                [NSString stringWithUTF8String:"green"],
                                [NSString stringWithUTF8String:"blue"], nil];
  NSArray *values = [NSArray arrayWithObjects:fruits, colors, nil];
  NSArray *keys =
      [NSArray arrayWithObjects:[NSString stringWithUTF8String:"fruits"],
                                [NSString stringWithUTF8String:"colors"], nil];
  NSDictionary *dict = [NSDictionary dictionaryWithObjects:values forKeys:keys];

  NSData *archivedData = [NSKeyedArchiver archivedDataWithRootObject:dict];
  NSDictionary *unarchivedDict =
      [NSKeyedUnarchiver unarchiveObjectWithData:archivedData];

  if (![unarchivedDict isKindOfClass:[NSDictionary class]]) {
    [pool drain];
    return -1;
  }
  if ([unarchivedDict count] != [dict count]) {
    [pool drain];
    return -2;
  }
  if (![unarchivedDict isEqualToDictionary:dict]) {
    [pool drain];
    return -3;
  }

  NSArray *unarchivedFruits =
      [unarchivedDict objectForKey:[NSString stringWithUTF8String:"fruits"]];
  if (![unarchivedFruits isKindOfClass:[NSArray class]]) {
    [pool drain];
    return -4;
  }
  if (![unarchivedFruits isEqualToArray:fruits]) {
    [pool drain];
    return -5;
  }

  NSArray *unarchivedColors =
      [unarchivedDict objectForKey:[NSString stringWithUTF8String:"colors"]];
  if (![unarchivedColors isKindOfClass:[NSArray class]]) {
    [pool drain];
    return -6;
  }
  if (![unarchivedColors isEqualToArray:colors]) {
    [pool drain];
    return -7;
  }

  for (NSUInteger i = 0; i < [unarchivedFruits count]; i++) {
    if (![[unarchivedFruits objectAtIndex:i] isKindOfClass:[NSString class]]) {
      [pool drain];
      return -8;
    }
  }

  [pool drain];
  return 0;
}

int test_NSNumber_stringValue() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  NSNumber *num;
  NSString *result;
  NSString *expected;

  // Bool: YES -> "1"
  num = [NSNumber numberWithBool:YES];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"1"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -1;
  }

  // Bool: NO -> "0"
  num = [NSNumber numberWithBool:NO];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"0"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -2;
  }

  // Int: 0 -> "0"
  num = [NSNumber numberWithInt:0];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"0"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -3;
  }

  // Int: 42 -> "42"
  num = [NSNumber numberWithInt:42];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"42"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -4;
  }

  // Int: -100 -> "-100"
  num = [NSNumber numberWithInt:-100];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"-100"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -5;
  }

  // Int: INT_MAX -> "2147483647"
  num = [NSNumber numberWithInt:2147483647];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"2147483647"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -6;
  }

  // Int: INT_MIN -> "-2147483648"
  num = [NSNumber numberWithInt:-2147483648];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"-2147483648"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -7;
  }

  // LongLong: 0 -> "0"
  num = [NSNumber numberWithLongLong:0LL];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"0"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -8;
  }

  // LongLong: 9999999999 -> "9999999999"
  num = [NSNumber numberWithLongLong:9999999999LL];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"9999999999"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -9;
  }

  // LongLong: -9999999999 -> "-9999999999"
  num = [NSNumber numberWithLongLong:-9999999999LL];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"-9999999999"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -10;
  }

  // UnsignedInt: 0 -> "0"
  num = [NSNumber numberWithUnsignedInt:0U];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"0"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -11;
  }

  // UnsignedLongLong: 0 -> "0"
  num = [NSNumber numberWithUnsignedLongLong:0ULL];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"0"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -12;
  }

  // Float: 0.0 -> "0"
  num = [NSNumber numberWithFloat:0.0f];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"0"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -13;
  }

  // Float: 1.5 -> "1.5"
  num = [NSNumber numberWithFloat:1.5f];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"1.5"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -14;
  }

  // Float: -1.25 -> "-1.25"
  num = [NSNumber numberWithFloat:-1.25f];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"-1.25"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -15;
  }

  // Double: 0.0 -> "0"
  num = [NSNumber numberWithDouble:0.0];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"0"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -16;
  }

  // Double: 1.5 -> "1.5"
  num = [NSNumber numberWithDouble:1.5];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"1.5"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -17;
  }

  // Double: -1.25 -> "-1.25"
  num = [NSNumber numberWithDouble:-1.25];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"-1.25"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -18;
  }

  // Short: 0 -> "0"
  num = [NSNumber numberWithShort:0];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"0"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -19;
  }

  // Short: 100 -> "100"
  num = [NSNumber numberWithShort:100];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"100"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -20;
  }

  // Short: SHRT_MIN -> "-32768"
  num = [NSNumber numberWithShort:-32768];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"-32768"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -21;
  }

  // Short: SHRT_MAX -> "32767"
  num = [NSNumber numberWithShort:32767];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"32767"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -22;
  }

  // UnsignedShort: 0 -> "0"
  num = [NSNumber numberWithUnsignedShort:0];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"0"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -23;
  }

  // Char: 0 -> "0"
  num = [NSNumber numberWithChar:0];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"0"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -24;
  }

  // Char: 65 -> "65"
  num = [NSNumber numberWithChar:65];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"65"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -25;
  }

  // Char: SCHAR_MIN -> "-128"
  num = [NSNumber numberWithChar:-128];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"-128"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -26;
  }

  // Char: SCHAR_MAX -> "127"
  num = [NSNumber numberWithChar:127];
  result = [num stringValue];
  expected = [NSString stringWithUTF8String:"127"];
  if (![result isEqualToString:expected]) {
    [pool drain];
    return -27;
  }

  [pool drain];
  return 0;
}

@interface NotificationObserver : NSObject {
@public
  int receivedCount;
  id lastNotification;
}
- (void)handleNotification:(NSNotification *)notification;
@end

@implementation NotificationObserver
- (void)handleNotification:(NSNotification *)notification {
  receivedCount++;
  [lastNotification release];
  lastNotification = [notification retain];
}
- (void)dealloc {
  [lastNotification release];
  [super dealloc];
}
@end

// When name is nil, the observer should receive notifications of any name.
int test_NSNotificationCenter_addObserver_nilName() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  NSNotificationCenter *center = [NSNotificationCenter defaultCenter];
  NotificationObserver *observer = [NotificationObserver new];
  SEL sel = NSSelectorFromString(
      [NSString stringWithUTF8String:"handleNotification:"]);

  [center addObserver:observer selector:sel name:nil object:nil];

  [center postNotificationName:[NSString stringWithUTF8String:"FirstName"]
                        object:nil];
  if (observer->receivedCount != 1) {
    [center removeObserver:observer];
    [observer release];
    [pool drain];
    return -1;
  }

  [center postNotificationName:[NSString stringWithUTF8String:"SecondName"]
                        object:nil];
  if (observer->receivedCount != 2) {
    [center removeObserver:observer];
    [observer release];
    [pool drain];
    return -2;
  }

  // The last notification's name should match the most recently posted one.
  NSString *lastName = [observer->lastNotification name];
  NSString *expectedName = [NSString stringWithUTF8String:"SecondName"];
  if (![lastName isEqualToString:expectedName]) {
    [center removeObserver:observer];
    [observer release];
    [pool drain];
    return -3;
  }

  [center removeObserver:observer];
  [observer release];
  [pool drain];
  return 0;
}

// When name is nil but object is specified, only notifications from that
// sender (with any name) should be delivered to the observer.
int test_NSNotificationCenter_addObserver_nilName_withObject() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  NSNotificationCenter *center = [NSNotificationCenter defaultCenter];
  NotificationObserver *observer = [NotificationObserver new];
  SEL sel = NSSelectorFromString(
      [NSString stringWithUTF8String:"handleNotification:"]);

  NSObject *sender = [NSObject new];
  NSObject *otherSender = [NSObject new];

  [center addObserver:observer selector:sel name:nil object:sender];

  // Notification from the matching sender should be delivered, regardless of
  // the notification's name.
  [center postNotificationName:[NSString stringWithUTF8String:"AnyName"]
                        object:sender];
  if (observer->receivedCount != 1) {
    [center removeObserver:observer];
    [sender release];
    [otherSender release];
    [observer release];
    [pool drain];
    return -1;
  }

  // Notification from a different sender should be filtered out, even though
  // name is nil.
  [center postNotificationName:[NSString stringWithUTF8String:"AnyName"]
                        object:otherSender];
  if (observer->receivedCount != 1) {
    [center removeObserver:observer];
    [sender release];
    [otherSender release];
    [observer release];
    [pool drain];
    return -2;
  }

  // A different notification name from the matching sender should still be
  // delivered.
  [center postNotificationName:[NSString stringWithUTF8String:"OtherName"]
                        object:sender];
  if (observer->receivedCount != 2) {
    [center removeObserver:observer];
    [sender release];
    [otherSender release];
    [observer release];
    [pool drain];
    return -3;
  }

  [center removeObserver:observer];
  [sender release];
  [otherSender release];
  [observer release];
  [pool drain];
  return 0;
}

// An observer registered with name=nil should be properly unregistered by
// removeObserver:, so it must not receive any further notifications.
int test_NSNotificationCenter_addObserver_nilName_removeObserver() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  NSNotificationCenter *center = [NSNotificationCenter defaultCenter];
  NotificationObserver *observer = [NotificationObserver new];
  SEL sel = NSSelectorFromString(
      [NSString stringWithUTF8String:"handleNotification:"]);

  [center addObserver:observer selector:sel name:nil object:nil];

  [center postNotificationName:[NSString stringWithUTF8String:"BeforeRemove"]
                        object:nil];
  if (observer->receivedCount != 1) {
    [center removeObserver:observer];
    [observer release];
    [pool drain];
    return -1;
  }

  [center removeObserver:observer];

  [center postNotificationName:[NSString stringWithUTF8String:"AfterRemove"]
                        object:nil];
  if (observer->receivedCount != 1) {
    [observer release];
    [pool drain];
    return -2;
  }

  // Posting under a different name after removal should not deliver either.
  [center postNotificationName:[NSString stringWithUTF8String:"OtherName"]
                        object:nil];
  if (observer->receivedCount != 1) {
    [observer release];
    [pool drain];
    return -3;
  }

  [observer release];
  [pool drain];
  return 0;
}

int test_NSMutableArray_removeObjectsInArray_otherArray() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];

  // Duplicate objects are removed as well.
  NSMutableArray *array =
      [[NSMutableArray alloc] initWithObjects:@1, @2, @3, @4, @5, @2, nil];
  NSArray *otherArray = [[NSArray alloc] initWithObjects:@2, @4, @99, nil];
  [array removeObjectsInArray:otherArray];
  [otherArray release];

  if ([array count] != 3) {
    [array release];
    [pool drain];
    return -1;
  }

  // Expected: [1, 3, 5]
  NSArray *expectedArray = [[NSArray alloc] initWithObjects:@1, @3, @5, nil];
  if (![array isEqualToArray:expectedArray]) {
    [expectedArray release];
    [array release];
    [pool drain];
    return -2;
  }

  [expectedArray release];
  [array release];
  [pool drain];
  return 0;
}

@interface KVOObserver : NSObject {
@public
  int count;
  id lastNew;
  id lastOld;
  void *lastContext;
}
@end

@implementation KVOObserver
- (void)observeValueForKeyPath:(NSString *)keyPath
                      ofObject:(id)object
                        change:(NSDictionary *)change
                       context:(void *)context {
  count++;
  lastNew = [change objectForKey:NSKeyValueChangeNewKey];
  lastOld = [change objectForKey:NSKeyValueChangeOldKey];
  lastContext = context;
}
@end

// Changes its value the way NSUserDefaults does, with manual notifications.
@interface KVOObserved : NSObject {
  NSNumber *value;
}
@end

@implementation KVOObserved
// Otherwise real Foundation also notifies automatically from setValue:.
+ (BOOL)automaticallyNotifiesObserversForKey:(NSString *)key {
  return NO;
}
- (id)valueForKey:(NSString *)key {
  return value;
}
- (void)setValue:(NSNumber *)newValue {
  NSString *key = [NSString stringWithUTF8String:"value"];
  [self willChangeValueForKey:key];
  [newValue retain];
  [value release];
  value = newValue;
  [self didChangeValueForKey:key];
}
- (void)dealloc {
  [value release];
  [super dealloc];
}
@end

int test_KVO_manual_notifications() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  KVOObserved *object = [KVOObserved new];
  KVOObserver *observer = [KVOObserver new];
  NSString *key = [NSString stringWithUTF8String:"value"];
  static int context;
  int res = 0;

  [object
      addObserver:observer
       forKeyPath:key
          options:NSKeyValueObservingOptionNew | NSKeyValueObservingOptionOld |
                  NSKeyValueObservingOptionInitial
          context:&context];
  // Initial: the current value (none), and no old value.
  if (observer->count != 1 || observer->lastNew != [NSNull null] ||
      observer->lastOld != nil || observer->lastContext != &context) {
    res = -1;
  }

  [object setValue:[NSNumber numberWithInt:5]];
  if (!res && (observer->count != 2 || [observer->lastNew intValue] != 5 ||
               observer->lastOld != [NSNull null])) {
    res = -2;
  }

  [object setValue:[NSNumber numberWithInt:7]];
  if (!res && (observer->count != 3 || [observer->lastNew intValue] != 7 ||
               [observer->lastOld intValue] != 5)) {
    res = -3;
  }

  [object removeObserver:observer forKeyPath:key];
  [object setValue:[NSNumber numberWithInt:9]];
  if (!res && observer->count != 3) {
    res = -4;
  }

  [object release];
  [observer release];
  [pool drain];
  return res;
}

int test_NSDirectoryEnumerator() {
#ifdef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // This checks the app's sandbox (the bundle in the home directory) and
  // name-ordered entries, as on iPhone OS. macOS has neither.
  return 0;
#endif
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSFileManager *fm = [NSFileManager defaultManager];
  NSString *bundle = [NSString stringWithUTF8String:path_test_app()];
  NSString *testApp = [NSString stringWithUTF8String:"TestApp.app"];
  int res = 0;

  // The bundle's files, in name order, all at level 1.
  NSDirectoryEnumerator *e = [fm enumeratorAtPath:bundle];
  if ([[[e directoryAttributes] objectForKey:NSFileType]
          isEqualToString:NSFileTypeDirectory] == NO) {
    res = -1;
    goto out;
  }
  char last[256] = "";
  int count = 0;
  BOOL foundPlist = NO;
  for (NSString *name = [e nextObject]; name; name = [e nextObject]) {
    const char *c_name = [name UTF8String];
    if (strcmp(last, c_name) >= 0 || [e level] != 1) {
      res = -2;
      goto out;
    }
    strncpy(last, c_name, sizeof(last) - 1);
    if (!strcmp(c_name, "Info.plist")) {
      foundPlist = [[[e fileAttributes] objectForKey:NSFileType]
          isEqualToString:NSFileTypeRegular];
    }
    count++;
  }
  if (!foundPlist || count < 2 ||
      [[[fm enumeratorAtPath:bundle] allObjects] count] != count) {
    res = -3;
    goto out;
  }

  // Skipping the bundle when walking the app's home directory.
  e = [fm enumeratorAtPath:NSHomeDirectory()];
  BOOL foundBundle = NO;
  for (NSString *name = [e nextObject]; name; name = [e nextObject]) {
    if ([name isEqualToString:testApp]) {
      foundBundle = YES;
      if ([e level] != 1) {
        res = -4;
        goto out;
      }
      [e skipDescendents];
    } else if (!strncmp([name UTF8String], "TestApp.app/", 12)) {
      res = -5;
      goto out;
    }
  }
  if (!foundBundle) {
    res = -6;
    goto out;
  }

  // Without skipping, the bundle's files come next, at level 2.
  e = [fm enumeratorAtPath:NSHomeDirectory()];
  BOOL foundInBundle = NO;
  for (NSString *name = [e nextObject]; name; name = [e nextObject]) {
    if (!strcmp([name UTF8String], "TestApp.app/Info.plist")) {
      foundInBundle = [e level] == 2;
    }
  }
  if (!foundInBundle) {
    res = -7;
    goto out;
  }

  // URLs, only the top level.
  e = [fm enumeratorAtURL:[NSURL fileURLWithPath:NSHomeDirectory()]
      includingPropertiesForKeys:nil
                         options:
                             NSDirectoryEnumerationSkipsSubdirectoryDescendants
                    errorHandler:nil];
  foundBundle = NO;
  for (NSURL *url = [e nextObject]; url; url = [e nextObject]) {
    const char *path = [[url path] UTF8String];
    const char *slash = strrchr(path, '/');
    if (slash && !strcmp(slash, "/TestApp.app")) {
      foundBundle = YES;
    } else if (strstr(path, "/TestApp.app/")) {
      res = -8;
      goto out;
    }
  }
  if (!foundBundle) {
    res = -9;
  }

out:
  [pool drain];
  return res;
}

@interface IMPTarget : NSObject
- (int)triple:(int)x;
@end

@implementation IMPTarget
- (int)triple:(int)x {
  return x * 3;
}
@end

int test_methodForSelector() {
  IMPTarget *target = [IMPTarget new];
  int res = 0;

  // A method of the app's own.
  typedef int (*TripleIMP)(id, SEL, int);
  SEL triple = @selector(triple:);
  TripleIMP f = (TripleIMP)[IMPTarget instanceMethodForSelector:triple];
  if (!f || f(target, triple, 5) != 15 ||
      (TripleIMP)[target methodForSelector:triple] != f) {
    res = -1;
  }

  // A method implemented by the emulator.
  typedef NSUInteger (*RetainCountIMP)(id, SEL);
  SEL retainCount = @selector(retainCount);
  RetainCountIMP g =
      (RetainCountIMP)[IMPTarget instanceMethodForSelector:retainCount];
  if (!res && (!g || g(target, retainCount) != 1 ||
               (RetainCountIMP)[target methodForSelector:retainCount] != g)) {
    res = -2;
  }

  [target release];
  return res;
}

int test_nil_path_or_key() {
  if ([NSArray arrayWithContentsOfFile:nil] ||
      [NSMutableArray arrayWithContentsOfFile:nil] ||
      [NSDictionary dictionaryWithContentsOfFile:nil] ||
      [NSMutableDictionary dictionaryWithContentsOfFile:nil])
    return -1;
  if ([NSArray arrayWithContentsOfURL:nil] ||
      [NSMutableArray arrayWithContentsOfURL:nil] ||
      [NSDictionary dictionaryWithContentsOfURL:nil] ||
      [NSMutableDictionary dictionaryWithContentsOfURL:nil])
    return -2;
  NSDictionary *dict =
      [NSDictionary dictionaryWithObjects:[NSArray arrayWithObjects:@1, nil]
                                  forKeys:[NSArray arrayWithObjects:@2, nil]];
  if ([dict valueForKey:nil])
    return -3;
  NSMutableArray *array = [NSMutableArray array];
  [array removeLastObject];
  if ([array count] != 0)
    return -4;
  return 0;
}

int test_malloc_zone_basic() {
  malloc_zone_t *zone = malloc_create_zone(0, 0);
  unsigned char *p = malloc_zone_malloc(zone, 128);
  if (zone->size(zone, p) != 128) {
    return -1;
  }

  memset(p, 0xAB, 128);
  for (int i = 0; i < 128; i++) {
    if (p[i] != 0xAB) {
      malloc_zone_free(zone, p);
      malloc_destroy_zone(zone);
      return -2;
    }
  }
  malloc_zone_free(zone, p);
  malloc_destroy_zone(zone);

  return 0;
}

int test_malloc_zone_struct_dispatch() {
  malloc_zone_t *zone = malloc_default_zone();
  if (!zone)
    return -1;

  void *p = zone->malloc(zone, 128);
  if (!p)
    return -2;

  // malloc_size() uses the default zone. If the allocation did not work
  // this should cause a panic and thus fail the test.
  size_t sz = malloc_size(p);
  if (sz != 128) {
    zone->free(zone, p);
    return -3;
  }

  zone->free(zone, p);
  return 0;
}

int test_fcvt() {
  char *buf;
  int dec, sign;

  buf = fcvt(123.4567, 6, &dec, &sign);
  if (strcmp(buf, "123456700") != 0 || dec != 3 || sign != 0) {
    return -1;
  }

  buf = fcvt(123.4567, 2, &dec, &sign);
  if (strcmp(buf, "12346") != 0 || dec != 3 || sign != 0) {
    return -2;
  }

  buf = fcvt(0, 2, &dec, &sign);
  if (strcmp(buf, "00") != 0 || dec != 0 || sign != 0) {
    return -3;
  }

  buf = fcvt(6.491250038146973, 2, &dec, &sign);
  if (strcmp(buf, "649") != 0 || dec != 1 || sign != 0) {
    return -4;
  }

  buf = fcvt(-9.876, 10, &dec, &sign);
  if (strcmp(buf, "98760000000") != 0 || dec != 1 || sign != 1) {
    return -5;
  }

  buf = fcvt(0.125, 3, &dec, &sign);
  if (strcmp(buf, "125") != 0 || dec != 0 || sign != 0) {
    return -6;
  }

  buf = fcvt(0.00125, 5, &dec, &sign);
  if (strcmp(buf, "125") != 0 || dec != -2 || sign != 0) {
    return -7;
  }

  buf = fcvt(-0.00125, 5, &dec, &sign);
  if (strcmp(buf, "125") != 0 || dec != -2 || sign != 1) {
    return -8;
  }

  buf = fcvt(0.0001, 2, &dec, &sign);
  if (strcmp(buf, "") != 0 || dec != -2 || sign != 0) {
    return -9;
  }

  buf = fcvt(-0.0001, 2, &dec, &sign);
  if (strcmp(buf, "") != 0 || dec != -2 || sign != 1) {
    return -10;
  }

  buf = fcvt(1e-300, 5, &dec, &sign);
  if (strcmp(buf, "") != 0 || dec != -5 || sign != 0) {
    return -11;
  }

  buf = fcvt(0.004, 2, &dec, &sign);
  if (strcmp(buf, "") != 0 || dec != -2 || sign != 0) {
    return -12;
  }

  buf = fcvt(0.005, 2, &dec, &sign);
  if (strcmp(buf, "1") != 0 || dec != -1 || sign != 0) {
    return -13;
  }

  buf = fcvt(0.006, 2, &dec, &sign);
  if (strcmp(buf, "1") != 0 || dec != -1 || sign != 0) {
    return -14;
  }

  return 0;
}

#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
// touchHLE stores temporary files in the app's sandbox. On macOS, tmpfile()
// uses a shared directory whose contents may change independently of this test.
static int tempfile_directory_entry_count(void) {
  const char *home = getenv("HOME");
  if (home == NULL)
    return -1;

  char tmp_dir[1024];
  int len = snprintf(tmp_dir, sizeof(tmp_dir), "%s/tmp", home);
  if (len < 0 || (size_t)len >= sizeof(tmp_dir))
    return -1;

  DIR *dir = opendir(tmp_dir);
  if (dir == NULL)
    return -1;

  int count = 0;
  errno = 0;
  while (readdir(dir) != NULL)
    count++;
  int read_error = errno;
  if (closedir(dir) != 0 || read_error != 0)
    return -1;
  return count;
}
#endif

int test_tempfile() {
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  int entries_before = tempfile_directory_entry_count();
  if (entries_before < 0)
    return -1;
#endif

  FILE *files[2] = {NULL, NULL};
  const unsigned char contents[2][5] = {{'a', '\0', '\n', 0xff, 'z'},
                                        {'b', '\0', '\n', 0xfe, 'y'}};
  unsigned char buffer[sizeof(contents[0])];
  int result = 0;

  for (int i = 0; i < 2; i++) {
    files[i] = tmpfile();
    if (files[i] == NULL) {
      result = -2;
      goto cleanup;
    }
    // Each stream starts empty and positioned at its beginning.
    if (ftell(files[i]) != 0 || fgetc(files[i]) != EOF || !feof(files[i])) {
      result = -3;
      goto cleanup;
    }
    if (fseek(files[i], 0, SEEK_SET) != 0 || feof(files[i])) {
      result = -4;
      goto cleanup;
    }
    // Flush before creating the next stream so buffered I/O cannot hide an
    // accidental reuse or truncation of the first file.
    if (fwrite(contents[i], 1, sizeof(contents[i]), files[i]) !=
            sizeof(contents[i]) ||
        fflush(files[i]) != 0) {
      result = -5;
      goto cleanup;
    }
  }

  for (int i = 0; i < 2; i++) {
    if (fseek(files[i], 0, SEEK_SET) != 0 ||
        fread(buffer, 1, sizeof(buffer), files[i]) != sizeof(buffer) ||
        memcmp(buffer, contents[i], sizeof(buffer)) != 0) {
      result = -6;
      goto cleanup;
    }
    if (fgetc(files[i]) != EOF || !feof(files[i])) {
      result = -7;
      goto cleanup;
    }
    // Closing the first stream must leave the second stream usable.
    int close_result = fclose(files[i]);
    files[i] = NULL;
    if (close_result != 0) {
      result = -8;
      goto cleanup;
    }
  }

cleanup:
  for (int i = 0; i < 2; i++) {
    if (files[i] != NULL)
      fclose(files[i]);
  }
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  if (result == 0 && tempfile_directory_entry_count() != entries_before)
    result = -9;
#endif
  return result;
}

static NSDictionary *game(const char *name, bool free, int price) {
  NSArray *keys =
      [NSArray arrayWithObjects:[NSString stringWithUTF8String:"name"],
                                [NSString stringWithUTF8String:"isFree"],
                                [NSString stringWithUTF8String:"price"], nil];
  NSArray *values =
      [NSArray arrayWithObjects:[NSString stringWithUTF8String:name],
                                [NSNumber numberWithBool:free],
                                [NSNumber numberWithInt:price], nil];
  return [NSDictionary dictionaryWithObjects:values forKeys:keys];
}

static int count_matching(NSArray *games, const char *format, ...) {
  // Only %@ and %K strings are passed by these tests.
  va_list ap;
  va_start(ap, format);
  id arg = va_arg(ap, id);
  va_end(ap);
  NSString *f = [NSString stringWithUTF8String:format];
  NSPredicate *p = [NSPredicate predicateWithFormat:f, arg];
  return (int)[[games filteredArrayUsingPredicate:p] count];
}

int test_NSPredicate() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSArray *games = [NSArray arrayWithObjects:game("Solitaire", true, 0),
                                             game("Mahjongg", false, 199),
                                             game("NinJump", false, 99), nil];
  NSString *jump = [NSString stringWithUTF8String:"jump"];
  NSString *price = [NSString stringWithUTF8String:"price"];
  int res = 0;
  if (count_matching(games, "isFree == YES", nil) != 1)
    res = -1;
  else if (count_matching(games, "isFree == NO", nil) != 2)
    res = -2;
  else if (count_matching(games, "price > 50 AND NOT (price >= 199)", nil) != 1)
    res = -3;
  else if (count_matching(games, "name CONTAINS[c] %@", jump) != 1 ||
           count_matching(games, "name CONTAINS %@", jump) != 0)
    res = -4;
  else if (count_matching(games, "%K < 100 || name BEGINSWITH 'Mah'", price) !=
           3)
    res = -5;
  else if (count_matching(games, "name == \"Mahjongg\"", nil) != 1 ||
           count_matching(games, "name != nil", nil) != 3)
    res = -6;
  else if (![[NSPredicate
               predicateWithFormat:[NSString stringWithUTF8String:"SELF == 3"]]
               evaluateWithObject:[NSNumber numberWithInt:3]])
    res = -7;
  else if (count_matching(games, "name MATCHES %@",
                          [NSString stringWithUTF8String:"M[a-z]+g"]) != 1 ||
           count_matching(games, "name MATCHES %@",
                          [NSString stringWithUTF8String:"Mah"]) != 0 ||
           count_matching(games, "name MATCHES[c] %@",
                          [NSString stringWithUTF8String:"nin.*"]) != 1)
    res = -8;
  [pool drain];
  return res;
}

// clang-format off
static void *pipe_writer(void *write_fd) {
  usleep(10000);
  write(*(int *)write_fd, "x", 1);
  return NULL;
}

int test_pipe() {
  int fds[2];
  char buf[4];
  fd_set set;
  struct timeval timeout = {0, 1000};
  pthread_t thread;
  if (pipe(fds) != 0) {
    return -1;
  }
  // Nothing to read yet.
  FD_ZERO(&set);
  FD_SET(fds[0], &set);
  if (select(fds[0] + 1, &set, NULL, NULL, &timeout) != 0 ||
      FD_ISSET(fds[0], &set)) {
    return -2;
  }
  fcntl(fds[0], F_SETFL, O_NONBLOCK);
  if (read(fds[0], buf, sizeof(buf)) != -1 || errno != EAGAIN) {
    return -3;
  }
  fcntl(fds[0], F_SETFL, 0);
  // select() with no timeout waits for another thread's write.
  pthread_create(&thread, NULL, pipe_writer, &fds[1]);
  FD_ZERO(&set);
  FD_SET(fds[0], &set);
  if (select(fds[0] + 1, &set, NULL, NULL, NULL) != 1 ||
      !FD_ISSET(fds[0], &set)) {
    return -4;
  }
  pthread_join(thread, NULL);
  if (read(fds[0], buf, sizeof(buf)) != 1 || buf[0] != 'x') {
    return -5;
  }
  // So does a blocking read.
  pthread_create(&thread, NULL, pipe_writer, &fds[1]);
  if (read(fds[0], buf, sizeof(buf)) != 1 || buf[0] != 'x') {
    return -6;
  }
  pthread_join(thread, NULL);
  // EOF once the write end is closed.
  close(fds[1]);
  if (read(fds[0], buf, sizeof(buf)) != 0) {
    return -7;
  }
  close(fds[0]);
  // Writing with the read end closed fails.
  if (pipe(fds) != 0) {
    return -8;
  }
  close(fds[0]);
  signal(SIGPIPE, SIG_IGN);
  if (write(fds[1], "x", 1) != -1 || errno != EPIPE) {
    return -9;
  }
  close(fds[1]);
  return 0;
}

int test_NSFileManager_destinationOfSymbolicLink() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSFileManager *fm = [NSFileManager defaultManager];
  NSString *missing = [NSString stringWithUTF8String:"/does/not/exist"];
  NSError *error = nil;
  int res = 0;
  // A real path that isn't a symbolic link.
  if ([fm destinationOfSymbolicLinkAtPath:NSHomeDirectory() error:&error] ||
      !error)
    res = -1;
  error = nil;
  if (res == 0 &&
      ([fm destinationOfSymbolicLinkAtPath:missing error:&error] ||
       [error code] != 260))
    res = -2;
  if (res == 0 &&
      [fm destinationOfSymbolicLinkAtPath:missing error:NULL])
    res = -3;
  [pool drain];
  return res;
}

int test_NSValue_getValue() {
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  // UIKit's NSValue methods.
  CGRect r = {{0, 0}, {0, 0}};
  [[NSValue valueWithCGRect:CGRectMake(1, 2, 3, 4)] getValue:&r];
  if (r.origin.x != 1 || r.origin.y != 2 || r.size.width != 3 ||
      r.size.height != 4)
    return -1;
  CGPoint p = {0, 0};
  [[NSValue valueWithCGPoint:CGPointMake(5, 6)] getValue:&p];
  if (p.x != 5 || p.y != 6)
    return -2;
#endif
  int i = 0;
  [[NSNumber numberWithInt:-7] getValue:&i];
  if (i != -7)
    return -3;
  double d = 0;
  [[NSNumber numberWithDouble:0.25] getValue:&d];
  if (d != 0.25)
    return -4;
  return 0;
}

int test_NSValue_nonretainedObject() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSObject *obj = [NSObject new];
  NSValue *a = [NSValue valueWithNonretainedObject:obj];
  NSValue *b = [NSValue valueWithNonretainedObject:obj];
  int res = 0;
  if ([obj retainCount] != 1)
    res = -1;
  else if ([a nonretainedObjectValue] != obj || [a pointerValue] != obj)
    res = -2;
  else if (a == b || ![a isEqual:b] || [a hash] != [b hash])
    res = -3;
  else if ([a isEqual:[NSValue valueWithNonretainedObject:pool]] ||
           [a isEqual:[NSNumber numberWithInt:(int)obj]])
    res = -4;
  // Usable as a dictionary key for the object.
  NSMutableDictionary *dict = [NSMutableDictionary new];
  [dict setObject:obj forKey:a];
  if (res == 0 && [dict objectForKey:b] != obj)
    res = -5;
  [dict release];
  [obj release];
  [pool drain];
  return res;
}

#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
int test_CGImageSource() {
  NSAutoreleasePool *pool = [NSAutoreleasePool new];
  NSURL *url = [NSURL
      fileURLWithPath:[NSString
                          stringWithUTF8String:"test_1x1_black_pixel.jpg"]];
  NSURL *missing = [NSURL
      fileURLWithPath:[NSString stringWithUTF8String:"/does/not/exist.png"]];
  int res = 0;
  CGImageSourceRef source = CGImageSourceCreateWithURL((CFURLRef)url, NULL);
  if (source == NULL || CGImageSourceGetStatus(source) != 0)
    res = -1;
  CFDictionaryRef props =
      res ? NULL : CGImageSourceCopyPropertiesAtIndex(source, 0, NULL);
  int width = 0;
  if (res == 0 &&
      (props == NULL ||
       !CFNumberGetValue(CFDictionaryGetValue(props,
                                              kCGImagePropertyPixelWidth),
                         kCFNumberIntType, &width) ||
       width != 1 ||
       CFDictionaryGetValue(props, kCGImagePropertyOrientation) != NULL))
    res = -2;
  CGImageRef image =
      res ? NULL : CGImageSourceCreateImageAtIndex(source, 0, NULL);
  if (res == 0 && (image == NULL || CGImageGetWidth(image) != 1 ||
                   CGImageSourceCreateImageAtIndex(source, 1, NULL) != NULL))
    res = -3;
  if (res == 0 && CGImageSourceCreateWithURL((CFURLRef)missing, NULL))
    res = -4;
  if (image)
    CGImageRelease(image);
  if (props)
    CFRelease(props);
  if (source)
    CFRelease(source);
  [pool drain];
  return res;
}
#endif

#define FUNC_DEF(func)                                                         \
  { &func, #func }
struct {
  int (*func)();
  const char *name;
} test_func_array[] = {
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
    // below tests are failing on macOS,
    // so we skip them
    FUNC_DEF(test_getcwd_chdir),
    FUNC_DEF(test_synchronized),
    FUNC_DEF(test_read_directory_as_fd),
    FUNC_DEF(test_pthread_get_stacksize_np),
    FUNC_DEF(test_cpp_virtual_inheritance),
#endif
    FUNC_DEF(test_qsort),
    FUNC_DEF(test_vsnprintf),
    FUNC_DEF(test_NSObject_self),
    FUNC_DEF(test_class_copyPropertyList),
    FUNC_DEF(test_statfs),
    FUNC_DEF(test_Foundation_small_gaps),
    FUNC_DEF(test_Foundation_constants),
    FUNC_DEF(test_CFArray_sort_and_copy),
    FUNC_DEF(test_NSAssertionHandler),
    FUNC_DEF(test_NSError),
    FUNC_DEF(test_NSURLConnection_offline),
    FUNC_DEF(test_NSNumber_objCType),
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
    FUNC_DEF(test_CALayer_drawInContext),
    FUNC_DEF(test_CALayer_border),
    FUNC_DEF(test_CALayer_presentationLayer),
    FUNC_DEF(test_CALayer_contentsScale),
    FUNC_DEF(test_CALayer_sublayerTransform),
    FUNC_DEF(test_CALayer_dynamic_properties),
    FUNC_DEF(test_UIScreen_displayLink),
    FUNC_DEF(test_GKSession),
    FUNC_DEF(test_UITextField_leftView),
    FUNC_DEF(test_CALayer_setNeedsDisplayInRect),
    FUNC_DEF(test_CALayer_layoutSublayers),
    FUNC_DEF(test_UIView_move_notifications),
#endif
    FUNC_DEF(test_NSDate_before_1970),
    FUNC_DEF(test_NSDate_timeIntervalSinceDate),
    FUNC_DEF(test_NSURLRequest_HTTPShouldHandleCookies),
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
    FUNC_DEF(test_NSTimer_invalidate_twice),
    FUNC_DEF(test_UIPickerView_rows),
    FUNC_DEF(test_UIDatePicker),
    FUNC_DEF(test_CALayer_renderInContext),
    FUNC_DEF(test_CALayer_setValue_forKeyPath),
#endif
    FUNC_DEF(test_NSClassFromString),
    FUNC_DEF(test_setValue_forKeyPath),
    FUNC_DEF(test_valueForKey),
    FUNC_DEF(test_NSString_ranges_and_encodings),
    FUNC_DEF(test_NSData_description),
    FUNC_DEF(test_CC_SHA256),
    FUNC_DEF(test_CCCrypt),
    FUNC_DEF(test_CCHmac),
    FUNC_DEF(test_sscanf),
    FUNC_DEF(test_swscanf),
    FUNC_DEF(test_realloc),
    FUNC_DEF(test_valloc),
    FUNC_DEF(test_atof),
    FUNC_DEF(test_strtof),
    FUNC_DEF(test_sem),
    FUNC_DEF(test_sem_open_excl),
    FUNC_DEF(test_mtsem),
    FUNC_DEF(test_sem_wait_cancel),
    FUNC_DEF(test_pthread_cleanup_push),
    FUNC_DEF(test_thread_suspend_resume),
    FUNC_DEF(test_CGAffineTransform),
    FUNC_DEF(test_strncpy),
    FUNC_DEF(test_strncat),
    FUNC_DEF(test_strlcpy),
    FUNC_DEF(test_setlocale),
    FUNC_DEF(test_strtoul),
    FUNC_DEF(test_strtol),
    FUNC_DEF(test_strtoll),
    FUNC_DEF(test_mktemp),
    FUNC_DEF(test_basename),
    FUNC_DEF(test_getpeername),
    FUNC_DEF(test_connect_udp),
    FUNC_DEF(test_gethostbyname),
    FUNC_DEF(test_dlsym_main_only),
    FUNC_DEF(test_recvfrom_blocking),
    FUNC_DEF(test_wcstol),
    FUNC_DEF(test_dirent),
    FUNC_DEF(test_scandir),
    FUNC_DEF(test_glob),
    FUNC_DEF(test_fnmatch),
    FUNC_DEF(test_strchr),
    FUNC_DEF(test_swprintf),
    FUNC_DEF(test_realpath),
    FUNC_DEF(test_ungetc),
    FUNC_DEF(test_fread_after_fclose),
    FUNC_DEF(test_fscanf),
    FUNC_DEF(test_fscanf_new),
    FUNC_DEF(test_fscanf_eof_before_match),
    FUNC_DEF(test_fscanf_eof_during_match),
    FUNC_DEF(test_fscanf_match_then_eof),
    FUNC_DEF(test_CFStringFind),
    FUNC_DEF(test_CFStringCreateWithCharacters),
    FUNC_DEF(test_strcspn),
    FUNC_DEF(test_sbrk),
    FUNC_DEF(test_CFAbsoluteTimeGetGregorianDate),
    FUNC_DEF(test_mktime_range),
    FUNC_DEF(test_mktime_normalizes),
    FUNC_DEF(test_chmod_rmdir),
    FUNC_DEF(test_CFGetTypeID),
    FUNC_DEF(test_NSDate_descriptionWithCalendarFormat),
    FUNC_DEF(test_CFStringGetBytes_wide),
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
    FUNC_DEF(test_CFHostStartInfoResolution),
#endif
    FUNC_DEF(test_OSAtomic_bits_and_spin_lock),
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
    FUNC_DEF(test_AudioUnit_mixer),
#endif
    FUNC_DEF(test_mbstowcs),
    FUNC_DEF(test_CFMutableString),
    FUNC_DEF(test_fwrite),
    FUNC_DEF(test_flockfile_basic),
    FUNC_DEF(test_flockfile_recursive),
    FUNC_DEF(test_ftrylockfile_unlocked),
    FUNC_DEF(test_ftrylockfile_locked_by_other_thread),
    FUNC_DEF(test_flockfile_blocks_other_thread),
    FUNC_DEF(test_flockfile_io_while_locked),
    FUNC_DEF(test_open),
    FUNC_DEF(test_close),
    FUNC_DEF(test_cond_var),
    FUNC_DEF(test_cond_var_static),
    FUNC_DEF(test_cond_timedwait_signaled_before_timeout),
    FUNC_DEF(test_cond_timedwait_past_deadline),
    FUNC_DEF(test_cond_timedwait_times_out_when_all_blocked),
    FUNC_DEF(test_cond_timedwait_timeout_waits_for_mutex),
    FUNC_DEF(test_cond_timedwait_broadcast),
    FUNC_DEF(test_cond_timedwait_flag_not_sticky),
    FUNC_DEF(test_cond_timedwait_sibling_not_dropped),
    FUNC_DEF(test_pthread_mutex_normal),
    FUNC_DEF(test_pthread_mutex_recursive_trylock),
    FUNC_DEF(test_NSConditionLock_init),
    FUNC_DEF(test_NSConditionLock_lock_unlock),
    FUNC_DEF(test_NSConditionLock_tryLockWhenCondition),
    FUNC_DEF(test_NSConditionLock_tryLock_contended),
    FUNC_DEF(test_NSConditionLock_producer_consumer),
    FUNC_DEF(test_NSThread_isMainThread),
    FUNC_DEF(test_kCFAbsoluteTimeIntervalSince1970),
    FUNC_DEF(test_NSThread_isExecuting_isFinished),
    FUNC_DEF(test_NSThread_exit_pthread_exit),
    FUNC_DEF(test_NSOperationQueue),
    FUNC_DEF(test_NSPort),
    FUNC_DEF(test_NSRunLoop_runMode),
    FUNC_DEF(test_NSCalendar),
    FUNC_DEF(test_NSDictionary_subclass),
    FUNC_DEF(test_NSSortDescriptor_selector),
    FUNC_DEF(test_NSMutableSet_addObjectsFromArray),
    FUNC_DEF(test_class_cluster_subclasses),
    FUNC_DEF(test_NSDictionary_values),
    FUNC_DEF(test_NSDictionary_objectsAndKeys_empty),
    FUNC_DEF(test_CFMutableDictionary_NullCallbacks),
    FUNC_DEF(test_CFMutableDictionary_CustomCallbacks_PrimitiveTypes),
    FUNC_DEF(test_CFMutableDictionary_CustomCallbacks_CFTypes),
    FUNC_DEF(test_lrint),
    FUNC_DEF(test_fesetround),
    FUNC_DEF(test_ldexp),
    FUNC_DEF(test_maskrune),
    FUNC_DEF(test_frexpf),
    FUNC_DEF(test_frexp),
    FUNC_DEF(test_setjmp),
    FUNC_DEF(test_inet_addr),
    FUNC_DEF(test_inet_ntop),
    FUNC_DEF(test_inet_ntoa),
    FUNC_DEF(test_inet_pton),
    FUNC_DEF(test_CFURL),
    FUNC_DEF(test_CFNumberCompare_simple),
    FUNC_DEF(test_CFNumberCompare_extended),
    FUNC_DEF(test_memset_pattern),
    FUNC_DEF(test_CGGeometry),
    FUNC_DEF(test_CFBundle_info_keys),
    FUNC_DEF(test_CFBundleCopyResourceURLsOfType),
    FUNC_DEF(test_CFURLHasDirectoryPath),
    FUNC_DEF(test_CGImage_JPEG),
    FUNC_DEF(test_CGContext_paths),
    FUNC_DEF(test_CGContext_shouldAntialias),
    FUNC_DEF(test_CGContext_zero_line_width),
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
    FUNC_DEF(test_UIGraphicsImageContext),
    FUNC_DEF(test_UIProgressView),
    FUNC_DEF(test_UIImage_drawAtPoint),
    FUNC_DEF(test_UITouch_copy),
    FUNC_DEF(test_NSString_drawAtPoint_baselineAdjustment),
    FUNC_DEF(test_UIImage_drawAsPatternInRect),
    FUNC_DEF(test_UIImagePNGRepresentation),
    FUNC_DEF(test_CGImageGetAlphaInfo),
    FUNC_DEF(test_UIImageJPEGRepresentation),
#endif
    FUNC_DEF(test_NSPropertyListSerialization),
    FUNC_DEF(test_NSPropertyListSerialization_unsigned),
    FUNC_DEF(test_NSPropertyListSerialization_mutable_data),
    FUNC_DEF(test_NSPropertyListSerialization_old_date),
    FUNC_DEF(test_NSNumber_small_ints),
    FUNC_DEF(test_CGContext_clip),
    FUNC_DEF(test_CGContextAddArc),
    FUNC_DEF(test_CGImageMaskCreate),
    FUNC_DEF(test_CGLayer),
    FUNC_DEF(test_NSMutableString_deleteCharactersInRange),
    FUNC_DEF(test_NSMutableString_insertString_atIndex),
    FUNC_DEF(test_NSString_stringByReplacingOccurrencesOfString),
    FUNC_DEF(test_NSString_stringByReplacingOccurrencesOfString_options_range),
    FUNC_DEF(test_NSString_stringByReplacingCharactersInRange),
    FUNC_DEF(test_NSString_compare_options),
    FUNC_DEF(test_NSURL_query),
    FUNC_DEF(test_NSString_pathWithComponents),
    FUNC_DEF(test_strptime),
    FUNC_DEF(test_uname),
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
    FUNC_DEF(test_AudioQueueGetCurrentTime),
#endif
    FUNC_DEF(test_asctime),
    FUNC_DEF(test_CGFontCreateWithFontName),
    FUNC_DEF(test_CGContextGetTextPosition),
    FUNC_DEF(test_NSString_initWithData_nil),
    FUNC_DEF(test_NSString_dataUsingEncoding),
    FUNC_DEF(test_CFRunLoopSource),
    FUNC_DEF(test_NSString_initWithCString_ShiftJIS),
    FUNC_DEF(test_NSString_initWithCharactersNoCopy),
    FUNC_DEF(test_strftime),
    FUNC_DEF(test_wcsftime),
    FUNC_DEF(test_RespondsToSelector),
    FUNC_DEF(test_class_getInstanceMethod),
    FUNC_DEF(test_NSKeyedArchiver_encodeIntForKey),
    FUNC_DEF(test_NSKeyedArchiver_NSDate),
    FUNC_DEF(test_NSKeyedArchiver_NSData),
    FUNC_DEF(test_NSKeyedArchiver_NSKeyedUnarchiver),
    FUNC_DEF(test_NSKeyedArchiver_NSDictionary_of_NSArray_of_NSStrings),
    FUNC_DEF(test_AutoreleasePool),
    FUNC_DEF(test_NSNumber_stringValue),
    FUNC_DEF(test_NSMethodSignature),
    FUNC_DEF(test_NSInvocation),
    FUNC_DEF(test_NSTimer_invocation),
    FUNC_DEF(test_NSInvocation_scalarArguments),
    FUNC_DEF(test_NSInvocationOperation_invocation),
    FUNC_DEF(test_NSInvocation_invokeWithTarget),
    FUNC_DEF(test_NSInvocation_retainArguments),
    FUNC_DEF(test_NSInvocation_pointer),
    FUNC_DEF(test_Initialize),
    FUNC_DEF(test_NSNotificationCenter_addObserver_nilName),
    FUNC_DEF(test_NSNotificationCenter_addObserver_nilName_withObject),
    FUNC_DEF(test_NSNotificationCenter_addObserver_nilName_removeObserver),
    FUNC_DEF(test_NSMutableArray_removeObjectsInArray_otherArray),
    FUNC_DEF(test_KVO_manual_notifications),
    FUNC_DEF(test_NSDirectoryEnumerator),
    FUNC_DEF(test_methodForSelector),
    FUNC_DEF(test_nil_path_or_key),
    FUNC_DEF(test_malloc_zone_basic),
    FUNC_DEF(test_malloc_zone_struct_dispatch),
    FUNC_DEF(test_fcvt),
    FUNC_DEF(test_tempfile),
    FUNC_DEF(test_pipe),
    FUNC_DEF(test_NSScanner_scanDouble),
    FUNC_DEF(test_NSFileManager_destinationOfSymbolicLink),
    FUNC_DEF(test_NSValue_nonretainedObject),
    FUNC_DEF(test_NSValue_getValue),
#ifndef DEFINE_ME_WHEN_BUILDING_ON_MACOS
    FUNC_DEF(test_CGImageSource),
#endif
    FUNC_DEF(test_CFURLCreateAbsoluteURLWithBytes),
    FUNC_DEF(test_NSPredicate),
};
// clang-format on

int TestApp_cli_tests_main(void) {
#ifdef DEFINE_ME_WHEN_BUILDING_ON_MACOS
  setbuf(stdout, NULL);
#endif

  int tests_run = 0;
  int tests_passed = 0;

  int n = sizeof(test_func_array) / sizeof(test_func_array[0]);
  int i;
  for (i = 0; i < n; i++) {
    printf("%s: ", test_func_array[i].name);
    tests_run++;
    int latest_test_result = test_func_array[i].func();
    if (latest_test_result == 0) {
      printf("OK\n");
      tests_passed++;
    } else {
      printf("FAIL (%d)\n", latest_test_result);
    }
  }

  printf("Passed %d out of %d tests\n", tests_passed, tests_run);
  return tests_run == tests_passed ? 0 : 1;
}
