// watch-app <seconds to settle> <home folder> <executable> [document]
//
// Start an application with the given home folder and watch it from outside.
// Prints when its first window was on the screen, when the middle of that window
// looked as it does at the end, and what the process used, also some seconds after
// the contents were shown. The last picture is saved as the file NRR_WATCH_PICTURE
// names. "covered" tells that other windows hid this one. See benchmark-apps.py.
#include <ApplicationServices/ApplicationServices.h>
#include <dlfcn.h>
#include <fcntl.h>
#include <libproc.h>
#include <mach/mach_time.h>
#include <signal.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>

// Pictures are compared at this size, in gray. Every point is the average of a
// piece of the window as big as a letter or two.
enum { WIDTH = 80, HEIGHT = 55, MOST = 2000, LIMIT = 120000 };
// The memory in use is read this often, in milliseconds.
enum { EVERY = 100, READINGS = 10000 };
// No longer declared in the SDK, but still the only call that is quick enough.
typedef CGImageRef (*TakePicture)(CGRect, CGWindowListOption, CGWindowID, CGWindowImageOption);

static mach_timebase_info_data_t timebase;
static uint64_t started;

static double milliseconds(uint64_t ticks) {
    return (double)ticks * timebase.numer / timebase.denom / 1e6;
}

static double now(void) { return milliseconds(mach_absolute_time() - started); }

static struct rusage_info_v4 usage(pid_t pid) {
    struct rusage_info_v4 info = {0};
    proc_pid_rusage(pid, RUSAGE_INFO_V4, (rusage_info_t *)&info);
    return info;
}

static double cpu(pid_t pid) {
    struct rusage_info_v4 info = usage(pid);
    return milliseconds(info.ri_user_time + info.ri_system_time);
}

static struct { double time; uint64_t footprint; } readings[READINGS];
static int read_count;

static void read_memory(pid_t pid) {
    if (read_count && now() - readings[read_count - 1].time < EVERY) return;
    if (read_count == READINGS) return;
    uint64_t footprint = usage(pid).ri_phys_footprint;
    readings[read_count].time = now();
    readings[read_count++].footprint = footprint;
}

// The biggest window of the process on the screen, if it has one.
static CGWindowID window(pid_t pid) {
    CFArrayRef list = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID);
    CGWindowID found = kCGNullWindowID;
    double most = 300 * 200;
    for (CFIndex i = 0; list && i < CFArrayGetCount(list); i++) {
        CFDictionaryRef entry = CFArrayGetValueAtIndex(list, i);
        int owner = 0;
        double alpha = 0;
        CGRect bounds = CGRectZero;
        CFNumberGetValue(CFDictionaryGetValue(entry, kCGWindowOwnerPID), kCFNumberIntType, &owner);
        CFNumberGetValue(CFDictionaryGetValue(entry, kCGWindowAlpha), kCFNumberDoubleType, &alpha);
        CGRectMakeWithDictionaryRepresentation(CFDictionaryGetValue(entry, kCGWindowBounds), &bounds);
        if (owner == pid && alpha > 0 && bounds.size.width * bounds.size.height > most) {
            most = bounds.size.width * bounds.size.height;
            CFNumberGetValue(CFDictionaryGetValue(entry, kCGWindowNumber), kCFNumberIntType, &found);
        }
    }
    if (list) CFRelease(list);
    return found;
}

// Whether other windows hide this one. An application stops drawing a window that
// nobody can see, so its document never appears and the times mean nothing.
static bool hidden(CGWindowID id) {
    CGRect own = CGRectZero;
    CFArrayRef self = CGWindowListCopyWindowInfo(kCGWindowListOptionIncludingWindow, id);
    if (self && CFArrayGetCount(self))
        CGRectMakeWithDictionaryRepresentation(
            CFDictionaryGetValue(CFArrayGetValueAtIndex(self, 0), kCGWindowBounds), &own);
    if (self) CFRelease(self);
    if (CGRectIsEmpty(own)) return false;
    CFArrayRef above = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenAboveWindow, id);
    CGRect covers[64];
    int count = 0;
    for (CFIndex i = 0; above && i < CFArrayGetCount(above) && count < 64; i++) {
        CFDictionaryRef entry = CFArrayGetValueAtIndex(above, i);
        int layer = 1;
        double alpha = 0;
        CFNumberGetValue(CFDictionaryGetValue(entry, kCGWindowLayer), kCFNumberIntType, &layer);
        CFNumberGetValue(CFDictionaryGetValue(entry, kCGWindowAlpha), kCFNumberDoubleType, &alpha);
        // Layer 0 holds the windows of applications. Menus and the Dock lie above it.
        if (layer != 0 || alpha < 1) continue;
        CGRectMakeWithDictionaryRepresentation(CFDictionaryGetValue(entry, kCGWindowBounds),
                                               &covers[count]);
        count++;
    }
    if (above) CFRelease(above);
    // Hidden means that every point of a grid over the window lies below another window.
    for (int y = 0; y < 16; y++)
        for (int x = 0; x < 16; x++) {
            CGPoint point = {own.origin.x + own.size.width * (x + .5) / 16,
                             own.origin.y + own.size.height * (y + .5) / 16};
            bool below = false;
            for (int i = 0; i < count && !below; i++) below = CGRectContainsPoint(covers[i], point);
            if (!below) return false;
        }
    return true;
}

static CGImageRef picture(TakePicture take, CGWindowID id) {
    return take(CGRectNull, kCGWindowListOptionIncludingWindow, id,
                kCGWindowImageBoundsIgnoreFraming | kCGWindowImageNominalResolution);
}

static unsigned char *look(TakePicture take, CGWindowID id) {
    CGImageRef image = picture(take, id);
    if (!image) return NULL;
    unsigned char *pixels = calloc(WIDTH, HEIGHT);
    CGColorSpaceRef gray = CGColorSpaceCreateDeviceGray();
    CGContextRef context =
        CGBitmapContextCreate(pixels, WIDTH, HEIGHT, 8, WIDTH, gray, kCGImageAlphaNone);
    CGContextSetInterpolationQuality(context, kCGInterpolationHigh);
    CGContextDrawImage(context, CGRectMake(0, 0, WIDTH, HEIGHT), image);
    CGContextRelease(context);
    CGColorSpaceRelease(gray);
    CGImageRelease(image);
    return pixels;
}

// Whether two pictures show the same document. Only the middle counts, as the
// bars around it may be drawn later. A caret and the zoom with which macOS opens
// a window change less than one point in twenty.
static bool same(const unsigned char *a, const unsigned char *b) {
    int points = 0, different = 0;
    for (int y = HEIGHT / 5; y < HEIGHT * 4 / 5; y++)
        for (int x = WIDTH / 20; x < WIDTH * 9 / 10; x++, points++)
            different += abs(a[y * WIDTH + x] - b[y * WIDTH + x]) > 10;
    return different < points / 20;
}

static int fail(pid_t pid, const char *message) {
    fprintf(stderr, "%s\n", message);
    kill(pid, SIGKILL);
    waitpid(pid, NULL, 0);
    return 1;
}

int main(int argc, char **argv) {
    if (argc < 4) return fprintf(stderr, "usage: watch-app seconds home executable [document]\n"), 2;
    TakePicture take = (TakePicture)dlsym(RTLD_DEFAULT, "CGWindowListCreateImage");
    if (!take || !CGPreflightScreenCaptureAccess())
        return fprintf(stderr, "Pictures of a window need the screen recording permission\n"), 2;
    mach_timebase_info(&timebase);
    char home[1100], fixed[1100], temporary[1100];
    snprintf(home, sizeof home, "HOME=%s", argv[2]);
    snprintf(fixed, sizeof fixed, "CFFIXED_USER_HOME=%s", argv[2]);
    snprintf(temporary, sizeof temporary, "TMPDIR=%s", getenv("TMPDIR") ?: "/tmp");
    char *environment[] = {home, fixed, temporary, "PATH=/usr/bin:/bin", "LANG=en_US.UTF-8", NULL};
    posix_spawn_file_actions_t files;
    posix_spawn_file_actions_init(&files);
    posix_spawn_file_actions_addopen(&files, 1, "/dev/null", O_WRONLY, 0);
    posix_spawn_file_actions_addopen(&files, 2, "/dev/null", O_WRONLY, 0);
    pid_t pid;
    started = mach_absolute_time();
    if (posix_spawn(&pid, argv[3], &files, NULL, argv + 3, environment))
        return perror("Could not start the application"), 1;

    CGWindowID id;
    while (!(id = window(pid))) {
        if (now() > LIMIT || waitpid(pid, NULL, WNOHANG)) return fail(pid, "No window");
        usleep(1000);
    }
    double shown = now();

    // Take pictures until the process has used little CPU for a second.
    static unsigned char *pictures[MOST];
    static double times[MOST];
    int count = 0;
    double checked = shown, used = cpu(pid), busy = shown;
    while (count < MOST && now() < LIMIT && now() - busy < 1000) {
        double time = now();
        unsigned char *pixels = look(take, id);
        if (pixels) {
            // Keep the first of several equal pictures.
            if (count && same(pictures[count - 1], pixels)) free(pixels);
            else pictures[count] = pixels, times[count++] = time;
        } else {
            id = window(pid) ?: id;
        }
        read_memory(pid);
        if (time - checked > 100) {
            double total = cpu(pid);
            if (total - used > .05 * (time - checked)) busy = time;
            checked = time, used = total;
        }
        usleep(2000);
    }
    if (!count) return fail(pid, "No picture of the window");
    bool covered = hidden(id);
    int first = count - 1;
    while (first > 0 && same(pictures[first - 1], pictures[count - 1])) first--;
    struct rusage_info_v4 quiet = usage(pid);

    double idle_from = now(), idle_cpu = cpu(pid);
    double settled = times[first] + atof(argv[1]) * 1000;
    while (now() < settled) {
        usleep(10000);
        read_memory(pid);
    }
    double idle = (cpu(pid) - idle_cpu) / (now() - idle_from) * 1000;
    struct rusage_info_v4 end = usage(pid);
    covered = covered || hidden(id);
    if (waitpid(pid, NULL, WNOHANG)) return fail(pid, "The application quit");
    printf("{\"window_ms\": %.1f, \"content_ms\": %.1f, \"busy_ms\": %.1f, \"cpu_ms\": %.1f, "
           "\"instructions\": %llu, \"footprint\": %llu, \"peak_footprint\": %llu",
           shown, times[first], busy, milliseconds(quiet.ri_user_time + quiet.ri_system_time),
           quiet.ri_instructions, end.ri_phys_footprint, end.ri_lifetime_max_phys_footprint);
    if (settled > idle_from) printf(", \"idle_cpu_ms_per_s\": %.2f", idle);
    if (covered) printf(", \"covered\": true");
    const int seconds[] = {1, 5, 30};
    for (int i = 0; i < 3; i++) {
        double time = times[first] + seconds[i] * 1000;
        if (time > settled) break;
        int last = 0;
        while (last + 1 < read_count && readings[last + 1].time <= time) last++;
        printf(", \"footprint_%d_s\": %llu", seconds[i], readings[last].footprint);
    }
    puts("}");
    const char *path = getenv("NRR_WATCH_PICTURE");
    CGImageRef last = path ? picture(take, id) : NULL;
    if (last) {
        CFURLRef url = CFURLCreateFromFileSystemRepresentation(NULL, (const UInt8 *)path,
                                                               strlen(path), false);
        CGImageDestinationRef file =
            CGImageDestinationCreateWithURL(url, CFSTR("public.png"), 1, NULL);
        CGImageDestinationAddImage(file, last, NULL);
        CGImageDestinationFinalize(file);
    }
    kill(pid, SIGTERM);
    for (int i = 0; i < 100 && !waitpid(pid, NULL, WNOHANG); i++) usleep(20000);
    kill(pid, SIGKILL);
    return 0;
}
