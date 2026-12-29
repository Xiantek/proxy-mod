package com.autominer;

import java.text.Normalizer;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Rozpoznawanie numeru domu w menu serwera. */
final class HomeNumbers {
   private static final Pattern NUMBER = Pattern.compile("\\d+");

   private HomeNumbers() {
   }

   /** Pierwsza liczba w nazwie, np. „Dom #5” to 5. Brak liczby: -1. */
   static int first(String name) {
      Matcher m = NUMBER.matcher(Normalizer.normalize(name.replaceAll("§.", ""), Normalizer.Form.NFKC));
      return m.find() && m.group().length() < 6 ? Integer.parseInt(m.group()) : -1;
   }

   /** Numer w nazwie jest pewniejszy niż kolejność. Potem liczy się kolejność wełny, a na końcu łóżek. */
   static int pick(List<Integer> named, List<Integer> wool, List<Integer> beds, int number) {
      if (named.size() == 1) {
         return named.get(0);
      }

      List<Integer> homes = !wool.isEmpty() ? wool : beds;
      return number >= 1 && number <= homes.size() ? homes.get(number - 1) : -1;
   }
}
