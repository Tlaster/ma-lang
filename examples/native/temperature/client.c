#include "temperature.h"
#include "calibration.h"
#include <assert.h>
#include <stddef.h>

static unsigned calls;
static double seen;
double host_calibrate(double x) {
    ++calls;
    seen = x;
    return x + 1.0;
}

int main(void) {
    const double samples[] = {128, 0, -2.5, 1023};
    const double expected[] = {25, -39, -40.25, 472.5};
    for (size_t i = 0; i < sizeof samples / sizeof samples[0]; ++i) {
        calls = 0;
        double result = ma_temperature(samples[i]);
        assert(calls == 1 && seen == samples[i] * 0.5);
        assert(result == expected[i]);
    }
    return 0;
}
