package com.autominer;

import static org.junit.jupiter.api.Assertions.assertEquals;

import java.util.List;
import org.junit.jupiter.api.Test;

class HomeNumbersTest {
   @Test
   void numerZNazwy() {
      assertEquals(5, HomeNumbers.first("§aDom #5 (kliknij 1 raz)"));
      assertEquals(3, HomeNumbers.first("Home ３"));
      assertEquals(-1, HomeNumbers.first("Dom w kopalni"));
   }

   @Test
   void nazwaWygrywaZKolejnoscia() {
      List<Integer> wool = List.of(11, 12, 13, 14, 15);
      assertEquals(13, HomeNumbers.pick(List.of(), wool, List.of(), 3));
      assertEquals(15, HomeNumbers.pick(List.of(), wool, List.of(), 5));
      assertEquals(20, HomeNumbers.pick(List.of(20), wool, List.of(), 5));
      assertEquals(4, HomeNumbers.pick(List.of(), List.of(), List.of(2, 4), 2));
   }

   @Test
   void bezPewnosciNieKlika() {
      assertEquals(-1, HomeNumbers.pick(List.of(), List.of(11, 12), List.of(), 5));
      assertEquals(-1, HomeNumbers.pick(List.of(), List.of(), List.of(), 1));
   }
}
