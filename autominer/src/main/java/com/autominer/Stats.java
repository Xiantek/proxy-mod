package com.autominer;

/** Zebrane rudy minuta po minucie, do wykresu z ostatniej godziny. */
final class Stats {
   static final int MINUTES = 60;
   private static final int[] ITEMS = new int[MINUTES];
   private static long minute = -1L;
   private static int last;
   private static int used;

   private Stats() {
   }

   static void reset() {
      java.util.Arrays.fill(ITEMS, 0);
      minute = -1L;
      last = 0;
      used = 0;
   }

   /** Liczy się tylko czas kopania, więc przerwy nie robią dziur w wykresie. */
   static void tick(long minedMs, int total) {
      long now = minedMs / 60000L;
      if (minute < 0L || now < minute || total < last) {
         reset();
         minute = now;
         last = total;
         used = 1;
      }

      while (minute < now) {
         System.arraycopy(ITEMS, 1, ITEMS, 0, MINUTES - 1);
         ITEMS[MINUTES - 1] = 0;
         minute++;
         used = Math.min(MINUTES, used + 1);
      }

      ITEMS[MINUTES - 1] += total - last;
      last = total;
   }

   /** Od najstarszej minuty kopania do teraz. */
   static int[] values() {
      return java.util.Arrays.copyOfRange(ITEMS, MINUTES - used, MINUTES);
   }
}
