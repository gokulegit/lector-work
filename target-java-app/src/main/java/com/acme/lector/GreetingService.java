package com.acme.lector;

public class GreetingService {
    public String greet(String name) {
        if (name.length() == 0) {
            return "Hello, stranger";
        }

        return "Hello, " + name;
    }
}
